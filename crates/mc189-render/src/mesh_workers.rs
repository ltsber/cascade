//! Asynchronous chunk-meshing worker pool.
//!
//! Meshes owned [`MesherSnapshot`]s on background threads so the
//! caller thread never runs the mesher synchronously. A snapshot is
//! plain owned data (copied `Vec`s of `Copy` scalars, no references
//! into a live chunk or world-access object), so it can be moved to
//! a worker and meshed with [`mesh_section_snapshot`] using only
//! shared read-only [`Arc<AtlasIndex>`] / `Option<Arc<BlockModelSet>>`
//! context. Capturing a snapshot (on the thread that owns the live
//! world) covers the meshed range plus a one-cell halo on every
//! axis — for a column that is 18x258x18 stored cells — which
//! contains every neighbour block/light/biome sample the mesher
//! makes for border faces, AO and fluid corners.
//!
//! # Ordering and cancellation
//!
//! Results may arrive in any order. Each job is keyed by its chunk
//! position and meshed range ([`MeshJobKey`]) and stamped with a
//! per-key [`GenerationToken`] generation counter: submitting a new
//! job for a key supersedes the previous one, and
//! [`MeshWorkerPool::invalidate_key`] /
//! [`MeshWorkerPool::invalidate_chunk`] bump the generation so a
//! queued or running job's result is stale. Staleness is checked
//! when a worker dispatches a job (stale queued jobs are dropped
//! without meshing) and again when results are collected
//! ([`MeshWorkerPool::poll_results`] drops stale results instead of
//! returning them). The caller applies returned results by
//! `(pos, token)` and uploads them on its own thread; a result for
//! an old generation must never be applied, which the pool already
//! guarantees by filtering at collection time.
//!
//! A worker that panics while meshing drops that job (counted in
//! [`PoolStats::dropped_panic`]) and continues with the next job;
//! the pool stays usable.
//!
//! # Worker count
//!
//! [`MeshWorkerPool::with_default_workers`] sizes the pool with
//! [`optimal_worker_count`]: `clamp(max(n / 3, n - 6), 1, 4)` over
//! the available parallelism `n` (the same shape as the reference
//! `ChunkBuilder` pool sizing, with a tighter cap of 4 so cores stay
//! available for the caller, simulation and driver threads). On a
//! 4-core host this yields a single worker. [`MeshWorkerPool::new`]
//! takes an explicit count for callers that want a different split
//! (a count of 0 selects the default).

use crate::atlas::AtlasIndex;
use crate::block_models::BlockModelSet;
use crate::mesher::{mesh_section_snapshot, MeshedChunk, MesherSnapshot};
use crate::RenderOpts;
use mc189_core::ChunkPos;
use mc189_world::{Chunk, WorldAccess};
use std::collections::{HashMap, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{mpsc, Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};

/// Compile-time proof that the types crossing to worker threads are
/// `Send + Sync`: snapshots are `Vec`s of `Copy` scalars with no
/// borrowed world, and the shared atlas/model context is plain
/// owned data behind `Arc`.
const fn assert_send_sync<T: Send + Sync>() {}
const _: fn() = assert_send_sync::<MesherSnapshot>;
const _: fn() = assert_send_sync::<MeshedChunk>;
const _: fn() = assert_send_sync::<Arc<AtlasIndex>>;
const _: fn() = assert_send_sync::<Arc<BlockModelSet>>;

/// Shared read-only meshing context owned by the pool and cloned
/// (as `Arc`s) into every worker.
#[derive(Clone)]
pub struct MeshContext {
    pub atlas: Arc<AtlasIndex>,
    pub models: Option<Arc<BlockModelSet>>,
    pub opts: RenderOpts,
}

impl MeshContext {
    pub fn new(
        atlas: Arc<AtlasIndex>,
        models: Option<Arc<BlockModelSet>>,
        opts: RenderOpts,
    ) -> Self {
        Self {
            atlas,
            models,
            opts,
        }
    }
}

/// Identity of one meshed range: chunk position plus the exact
/// world-space origin and size recorded in the snapshot. A column
/// job and a single-section job for the same chunk therefore have
/// different keys and do not supersede each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MeshJobKey {
    pub pos: ChunkPos,
    pub mesh_origin: [i32; 3],
    pub mesh_size: [usize; 3],
}

impl MeshJobKey {
    /// Key of a snapshot's meshed range.
    pub fn from_snapshot(snap: &MesherSnapshot) -> Self {
        Self {
            pos: snap.chunk_pos(),
            mesh_origin: snap.mesh_origin,
            mesh_size: snap.mesh_size,
        }
    }

    /// Key of a whole-column job for `pos` (16x256x16 at y=0).
    pub fn column(pos: ChunkPos) -> Self {
        Self {
            pos,
            mesh_origin: [pos.x * 16, 0, pos.z * 16],
            mesh_size: [16, 256, 16],
        }
    }

    /// Key of the single-section job `section_y` (0..16) of `pos`.
    pub fn section(pos: ChunkPos, section_y: u8) -> Self {
        Self {
            pos,
            mesh_origin: [pos.x * 16, section_y as i32 * 16, pos.z * 16],
            mesh_size: [16, 16, 16],
        }
    }
}

/// Generation stamp of a job for one [`MeshJobKey`]. Only the most
/// recently issued generation for a key is current; older results
/// are dropped by the pool before they are returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GenerationToken {
    pub key: MeshJobKey,
    pub generation: u64,
}

impl GenerationToken {
    pub fn pos(&self) -> ChunkPos {
        self.key.pos
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
}

/// Handle of one submitted job: a pool-wide sequence number plus
/// the job's generation token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JobId {
    seq: u64,
    token: GenerationToken,
}

impl JobId {
    /// Pool-wide monotonic sequence number (starts at 1).
    pub fn seq(&self) -> u64 {
        self.seq
    }

    pub fn token(&self) -> GenerationToken {
        self.token
    }

    pub fn generation(&self) -> u64 {
        self.token.generation
    }

    pub fn pos(&self) -> ChunkPos {
        self.token.key.pos
    }

    pub fn key(&self) -> MeshJobKey {
        self.token.key
    }
}

/// Cumulative pool counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PoolStats {
    pub submitted: u64,
    pub delivered: u64,
    pub dropped_stale: u64,
    pub dropped_panic: u64,
    pub dropped_shutdown: u64,
}

/// Pool worker count for `parallelism` available cores:
/// `clamp(max(n / 3, n - 6), 1, 4)`.
pub fn optimal_worker_count(parallelism: usize) -> usize {
    let by_third = parallelism / 3;
    let leaving_six = parallelism.saturating_sub(6);
    by_third.max(leaving_six).clamp(1, 4)
}

/// [`optimal_worker_count`] applied to this process's available
/// parallelism (1 when it cannot be determined).
pub fn default_worker_count() -> usize {
    let n = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    optimal_worker_count(n)
}

/// One queued meshing job: the owned snapshot plus its key/token.
struct MeshJob {
    seq: u64,
    token: GenerationToken,
    snapshot: MesherSnapshot,
}

struct Inner {
    queue: VecDeque<MeshJob>,
    shutdown: bool,
    generations: HashMap<MeshJobKey, u64>,
    next_seq: u64,
    in_flight: usize,
    /// Submitted jobs not yet accounted: queued + running +
    /// completed-but-not-yet-collected. See
    /// [`MeshWorkerPool::pending_count`].
    outstanding: usize,
    stats: PoolStats,
}

impl Inner {
    fn is_current(&self, token: &GenerationToken) -> bool {
        self.generations.get(&token.key) == Some(&token.generation)
    }
}

struct Shared {
    inner: Mutex<Inner>,
    available: Condvar,
    context: MeshContext,
}

type MeshResult = (ChunkPos, GenerationToken, MeshedChunk);

/// Lock recovering from poisoning: the critical sections are short
/// bookkeeping operations that do not panic, and a poisoned lock
/// must not wedge the pool if a worker ever panics nearby.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Background meshing pool. All methods take `&self` (submission
/// and polling are safe from multiple threads); results are
/// collected with [`MeshWorkerPool::poll_results`], which never
/// blocks. Dropping the pool or calling
/// [`MeshWorkerPool::close`] stops and joins the workers.
pub struct MeshWorkerPool {
    shared: Arc<Shared>,
    results: Mutex<mpsc::Receiver<MeshResult>>,
    handles: Vec<JoinHandle<()>>,
    worker_count: usize,
}

impl MeshWorkerPool {
    /// Pool with an explicit `workers` count (0 selects
    /// [`default_worker_count`]) meshing with `context`.
    pub fn new(workers: usize, context: MeshContext) -> Self {
        let worker_count = if workers == 0 {
            default_worker_count()
        } else {
            workers
        };
        Self::spawn(worker_count, context)
    }

    /// Convenience constructor taking the context parts directly.
    pub fn new_with_context(
        workers: usize,
        atlas: Arc<AtlasIndex>,
        models: Option<Arc<BlockModelSet>>,
        opts: RenderOpts,
    ) -> Self {
        Self::new(workers, MeshContext::new(atlas, models, opts))
    }

    /// Pool sized by [`default_worker_count`].
    pub fn with_default_workers(context: MeshContext) -> Self {
        Self::spawn(default_worker_count(), context)
    }

    /// Pool sized by [`default_worker_count`], context parts given
    /// directly.
    pub fn with_default_workers_and_context(
        atlas: Arc<AtlasIndex>,
        models: Option<Arc<BlockModelSet>>,
        opts: RenderOpts,
    ) -> Self {
        Self::spawn(
            default_worker_count(),
            MeshContext::new(atlas, models, opts),
        )
    }

    fn spawn(worker_count: usize, context: MeshContext) -> Self {
        let shared = Arc::new(Shared {
            inner: Mutex::new(Inner {
                queue: VecDeque::new(),
                shutdown: false,
                generations: HashMap::new(),
                next_seq: 1,
                in_flight: 0,
                outstanding: 0,
                stats: PoolStats::default(),
            }),
            available: Condvar::new(),
            context,
        });
        let (result_tx, result_rx) = mpsc::channel::<MeshResult>();
        let mut handles = Vec::with_capacity(worker_count);
        for i in 0..worker_count {
            let worker_shared = Arc::clone(&shared);
            let worker_tx = result_tx.clone();
            let handle = thread::Builder::new()
                .name(format!("mc189-mesh-worker-{i}"))
                .spawn(move || run_worker(worker_shared, worker_tx))
                .expect("spawn mesh worker thread");
            handles.push(handle);
        }
        // Workers hold clones; dropping ours closes the channel
        // once every worker exits.
        drop(result_tx);
        Self {
            shared,
            results: Mutex::new(result_rx),
            handles,
            worker_count,
        }
    }

    /// Number of worker threads actually spawned.
    pub fn worker_count(&self) -> usize {
        self.worker_count
    }

    /// Queue `snapshot` for meshing on a worker and return its
    /// [`JobId`]. The snapshot's key/generation become the current
    /// generation for that key, superseding any older queued or
    /// running job for the same key.
    ///
    /// # Panics
    ///
    /// Panics if the pool has been shut down with
    /// [`MeshWorkerPool::close`].
    pub fn submit(&self, snapshot: MesherSnapshot) -> JobId {
        let key = MeshJobKey::from_snapshot(&snapshot);
        let mut inner = lock(&self.shared.inner);
        assert!(
            !inner.shutdown,
            "MeshWorkerPool::submit called on a shut-down pool"
        );
        let seq = inner.next_seq;
        inner.next_seq = seq
            .checked_add(1)
            .expect("mesh job sequence counter overflow");
        let generation = {
            let entry = inner.generations.entry(key).or_insert(0);
            *entry = entry
                .checked_add(1)
                .expect("mesh generation counter overflow");
            *entry
        };
        let token = GenerationToken { key, generation };
        inner.queue.push_back(MeshJob {
            seq,
            token,
            snapshot,
        });
        inner.outstanding += 1;
        inner.stats.submitted += 1;
        drop(inner);
        self.shared.available.notify_one();
        JobId { seq, token }
    }

    /// Capture a whole-column snapshot of `chunk` (on this thread,
    /// which must own the live world) and queue it. Equivalent to
    /// `submit(MesherSnapshot::capture_column(chunk, nbrs))`.
    pub fn submit_column(&self, chunk: &Chunk, nbrs: &dyn WorldAccess) -> JobId {
        self.submit(MesherSnapshot::capture_column(chunk, nbrs))
    }

    /// Capture a single-section snapshot of `chunk` and queue it.
    /// Equivalent to
    /// `submit(MesherSnapshot::capture_section(chunk, nbrs, section_y))`.
    pub fn submit_section(&self, chunk: &Chunk, nbrs: &dyn WorldAccess, section_y: u8) -> JobId {
        self.submit(MesherSnapshot::capture_section(chunk, nbrs, section_y))
    }

    /// Collect every result completed so far without blocking.
    /// Results whose token is no longer the current generation for
    /// their key are dropped and counted, never returned.
    ///
    /// Each entry is `(pos, token, MeshedChunk)`; `token.pos()`
    /// always equals `pos`, and `token.key()` distinguishes column
    /// jobs from section jobs of the same chunk.
    pub fn poll_results(&self) -> Vec<MeshResult> {
        let mut out = Vec::new();
        let rx = lock(&self.results);
        while let Ok((pos, token, mesh)) = rx.try_recv() {
            let mut inner = lock(&self.shared.inner);
            inner.outstanding = inner.outstanding.saturating_sub(1);
            if inner.is_current(&token) {
                inner.stats.delivered += 1;
                out.push((pos, token, mesh));
            } else {
                inner.stats.dropped_stale += 1;
            }
        }
        out
    }

    /// Jobs submitted but not yet delivered or dropped: queued,
    /// running, and completed-but-not-yet-collected.
    pub fn pending_count(&self) -> usize {
        lock(&self.shared.inner).outstanding
    }

    /// Current generation for `key` (0 if nothing was ever
    /// submitted or invalidated for it).
    pub fn current_generation(&self, key: MeshJobKey) -> u64 {
        lock(&self.shared.inner)
            .generations
            .get(&key)
            .copied()
            .unwrap_or(0)
    }

    /// Whether `token` is still the current generation for its key.
    pub fn is_current(&self, token: GenerationToken) -> bool {
        lock(&self.shared.inner).is_current(&token)
    }

    /// Invalidate `key`: bump its generation and return the new
    /// token. Queued jobs for the key are dropped at dispatch and
    /// running/completed results are dropped at collection.
    pub fn invalidate_key(&self, key: MeshJobKey) -> GenerationToken {
        let mut inner = lock(&self.shared.inner);
        let entry = inner.generations.entry(key).or_insert(0);
        *entry = entry
            .checked_add(1)
            .expect("mesh generation counter overflow");
        GenerationToken {
            key,
            generation: *entry,
        }
    }

    /// Invalidate every known key of chunk `pos` (used when the
    /// chunk is evicted or edited wholesale). Returns how many
    /// keys were bumped. Keys never submitted have no jobs to
    /// invalidate and will start at generation 1 on first submit.
    pub fn invalidate_chunk(&self, pos: ChunkPos) -> usize {
        let mut inner = lock(&self.shared.inner);
        let mut bumped = 0;
        for (key, generation) in inner.generations.iter_mut() {
            if key.pos == pos {
                *generation = generation
                    .checked_add(1)
                    .expect("mesh generation counter overflow");
                bumped += 1;
            }
        }
        bumped
    }

    pub fn stats(&self) -> PoolStats {
        lock(&self.shared.inner).stats
    }

    pub fn is_shutdown(&self) -> bool {
        lock(&self.shared.inner).shutdown
    }

    /// Shut the pool down: queued jobs are dropped, running jobs
    /// finish their current mesh (their results are discarded if
    /// not already collected), and worker threads are joined.
    /// Idempotent; results completed before shutdown remain
    /// collectable with [`MeshWorkerPool::poll_results`].
    pub fn close(&mut self) {
        {
            let mut inner = lock(&self.shared.inner);
            if !inner.shutdown {
                inner.shutdown = true;
                let abandoned = inner.queue.len();
                inner.queue.clear();
                inner.outstanding = inner.outstanding.saturating_sub(abandoned);
                inner.stats.dropped_shutdown += abandoned as u64;
            }
        }
        self.shared.available.notify_all();
        for handle in self.handles.drain(..) {
            // A worker only exits its loop via the shutdown flag;
            // a join error means it panicked outside the guarded
            // meshing call, which must not wedge shutdown.
            let _ = handle.join();
        }
    }

    /// Consume the pool and shut it down (see
    /// [`MeshWorkerPool::close`]).
    pub fn shutdown(mut self) {
        self.close();
    }
}

impl Drop for MeshWorkerPool {
    fn drop(&mut self) {
        self.close();
    }
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic payload".to_string()
    }
}

fn run_worker(shared: Arc<Shared>, result_tx: mpsc::Sender<MeshResult>) {
    loop {
        // Dispatch: pop one job, or exit when shut down with the
        // queue drained (close() also clears the queue).
        let job = {
            let mut inner = lock(&shared.inner);
            loop {
                if inner.shutdown {
                    return;
                }
                if let Some(job) = inner.queue.pop_front() {
                    inner.in_flight += 1;
                    break job;
                }
                inner = shared
                    .available
                    .wait(inner)
                    .unwrap_or_else(|e| e.into_inner());
            }
        };

        // Staleness check at dispatch: a superseded or invalidated
        // queued job is dropped without meshing.
        {
            let mut inner = lock(&shared.inner);
            if inner.shutdown || !inner.is_current(&job.token) {
                inner.in_flight -= 1;
                inner.outstanding = inner.outstanding.saturating_sub(1);
                if inner.shutdown {
                    inner.stats.dropped_shutdown += 1;
                } else {
                    inner.stats.dropped_stale += 1;
                }
                continue;
            }
        }

        let pos = job.token.pos();
        let snapshot = &job.snapshot;
        let context = &shared.context;
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            mesh_section_snapshot(
                snapshot,
                &context.opts,
                &context.atlas,
                context.models.as_deref(),
            )
        }));

        match outcome {
            Ok(mesh) => {
                let send = {
                    let mut inner = lock(&shared.inner);
                    inner.in_flight -= 1;
                    if inner.shutdown {
                        inner.outstanding = inner.outstanding.saturating_sub(1);
                        inner.stats.dropped_shutdown += 1;
                        false
                    } else if !inner.is_current(&job.token) {
                        inner.outstanding = inner.outstanding.saturating_sub(1);
                        inner.stats.dropped_stale += 1;
                        false
                    } else {
                        true
                    }
                };
                if send {
                    // Ownership of the outstanding count passes to
                    // the results channel; poll_results accounts
                    // it (delivered or stale-dropped) on receipt.
                    if result_tx.send((pos, job.token, mesh)).is_err() {
                        let mut inner = lock(&shared.inner);
                        inner.outstanding = inner.outstanding.saturating_sub(1);
                        inner.stats.dropped_stale += 1;
                    }
                }
            }
            Err(payload) => {
                // Panic isolation: drop this job, keep the worker.
                eprintln!(
                    "mc189-mesh-worker: dropped job {} for chunk {:?} after panic: {}",
                    job.seq,
                    pos,
                    panic_message(&*payload)
                );
                let mut inner = lock(&shared.inner);
                inner.in_flight -= 1;
                inner.outstanding = inner.outstanding.saturating_sub(1);
                inner.stats.dropped_panic += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atlas::AtlasIndex;
    use crate::mesher::{mesh_chunk_with_models, mesh_section};
    use mc189_core::{BiomeId, BlockId, BlockPos, BlockState};
    use std::collections::BTreeMap;
    use std::time::{Duration, Instant};

    /// Stub world with position-varying light/biome and neighbour
    /// fill outside the stored chunk, so border reads are exercised
    /// beyond a uniform stub.
    struct VarWorld {
        chunk: Chunk,
    }

    impl WorldAccess for VarWorld {
        fn block(&self, pos: BlockPos) -> BlockState {
            if pos.chunk_pos() == self.chunk.pos && (0..256).contains(&pos.y) {
                self.chunk
                    .get((pos.x & 15) as u8, pos.y as u16, (pos.z & 15) as u8)
            } else if (0..12).contains(&pos.y) {
                BlockState::new(BlockId::new(1), 0)
            } else {
                BlockState::AIR
            }
        }
        fn biome(&self, x: i32, z: i32) -> BiomeId {
            BiomeId([1, 4, 6, 5, 21][(x * 31 + z * 17).rem_euclid(5) as usize])
        }
        fn sky_light(&self, pos: BlockPos) -> u8 {
            (pos.x * 3 + pos.y * 5 + pos.z * 7).rem_euclid(16) as u8
        }
        fn block_light(&self, pos: BlockPos) -> u8 {
            if pos.x.rem_euclid(8) == 0 && pos.y.rem_euclid(16) == 0 {
                5
            } else {
                0
            }
        }
        fn is_chunk_loaded(&self, pos: ChunkPos) -> bool {
            pos == self.chunk.pos
        }
        fn chunk_if_loaded(&self, pos: ChunkPos) -> Option<&Chunk> {
            if pos == self.chunk.pos {
                Some(&self.chunk)
            } else {
                None
            }
        }
        fn height_at(&self, _x: i32, _z: i32) -> u16 {
            64
        }
    }

    fn test_atlas() -> AtlasIndex {
        let mut rects: BTreeMap<String, [u16; 4]> = BTreeMap::new();
        rects.insert("blocks/stone".to_string(), [0, 0, 16, 16]);
        rects.insert("missingno".to_string(), [16, 0, 16, 16]);
        AtlasIndex {
            rects,
            width: 256,
            height: 256,
            skipped: Vec::new(),
        }
    }

    fn context(atlas: AtlasIndex) -> MeshContext {
        MeshContext::new(Arc::new(atlas), None, RenderOpts::default())
    }

    /// Chunk exercising section borders (y 15/16, 31/32), chunk
    /// borders (x/z 0 and 15), fluids, glass, leaves, grass and AO
    /// occluders across the borders, at an arbitrary chunk position.
    fn rich_chunk(pos: ChunkPos, seed: u32) -> Chunk {
        let mut c = Chunk::new(pos);
        let stone = BlockState::new(BlockId::new(1), 0);
        let dirt = BlockState::new(BlockId::new(3), 0);
        let grass = BlockState::new(BlockId::new(2), 0);
        let glass = BlockState::new(BlockId::new(20), 0);
        let sand = BlockState::new(BlockId::new(12), 0);
        for x in 0..16u8 {
            for z in 0..16u8 {
                c.set(x, 12, z, stone).unwrap();
                c.set(x, 13, z, dirt).unwrap();
                if (x + z) % 3 == 0 {
                    c.set(x, 14, z, grass).unwrap();
                }
            }
        }
        c.set(0, 15, 8, glass).unwrap();
        c.set(0, 16, 8, sand).unwrap();
        c.set(0, 17, 8, stone).unwrap();
        c.set(15, 31, 15, stone).unwrap();
        c.set(15, 32, 15, grass).unwrap();
        c.set(15, 20, 15, glass).unwrap();
        c.set(8, 14, 8, stone).unwrap();
        c.set(9, 15, 9, stone).unwrap();
        c.set(9, 16, 9, stone).unwrap();
        c.set(8, 16, 8, dirt).unwrap();
        c.set(5, 15, 5, BlockState::new(BlockId::new(8), 0))
            .unwrap();
        c.set(5, 16, 5, BlockState::new(BlockId::new(8), 3))
            .unwrap();
        c.set(6, 16, 5, BlockState::new(BlockId::new(9), 8))
            .unwrap();
        c.set(3, 17, 3, BlockState::new(BlockId::new(18), 0))
            .unwrap();
        c.set(3, 18, 3, BlockState::new(BlockId::new(18), 1))
            .unwrap();
        c.set(0, 33, 0, stone).unwrap();
        if seed != 0 {
            let y = 40 + (seed % 20) as u16;
            c.set((seed % 16) as u8, y, ((seed * 3) % 16) as u8, stone)
                .unwrap();
            c.set(
                ((seed * 5) % 16) as u8,
                y + 1,
                ((seed * 7) % 16) as u8,
                glass,
            )
            .unwrap();
        }
        c
    }

    /// Poll until `want` results have been collected or the pool is
    /// fully drained; fail after the deadline.
    fn collect_until(pool: &MeshWorkerPool, want: usize, timeout: Duration) -> Vec<MeshResult> {
        let deadline = Instant::now() + timeout;
        let mut got = Vec::new();
        loop {
            got.extend(pool.poll_results());
            if got.len() >= want || (pool.pending_count() == 0 && got.len() >= want) {
                return got;
            }
            if Instant::now() > deadline {
                panic!(
                    "timed out collecting {want} results (got {}, pending {}, stats {:?})",
                    got.len(),
                    pool.pending_count(),
                    pool.stats()
                );
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Poll (discarding any results) until every submitted job has
    /// been accounted as delivered or dropped.
    fn drain_until_idle(pool: &MeshWorkerPool, timeout: Duration) -> Vec<MeshResult> {
        let deadline = Instant::now() + timeout;
        let mut got = Vec::new();
        loop {
            got.extend(pool.poll_results());
            if pool.pending_count() == 0 {
                // One last poll: a result may land between checks.
                got.extend(pool.poll_results());
                if pool.pending_count() == 0 {
                    return got;
                }
            }
            assert!(
                Instant::now() <= deadline,
                "pool never went idle (pending {}, stats {:?})",
                pool.pending_count(),
                pool.stats()
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn optimal_worker_count_matches_clamped_formula() {
        // clamp(max(n/3, n-6), 1, 4)
        let table = [
            (0usize, 1usize),
            (1, 1),
            (2, 1),
            (3, 1),
            (4, 1), // this host: one worker by default
            (5, 1),
            (6, 2),
            (8, 2),
            (9, 3),
            (11, 4), // max(3, 5) = 5, capped at 4
            (12, 4), // max(4, 6) = 6, capped at 4
            (32, 4),
        ];
        for (n, want) in table {
            assert_eq!(optimal_worker_count(n), want, "parallelism {n}");
        }
        assert!((1..=4).contains(&default_worker_count()));
    }

    #[test]
    fn snapshot_shapes_and_byte_costs() {
        let pos = ChunkPos::new(-2, 3);
        let c = Chunk::new(pos);
        let world = VarWorld { chunk: c.clone() };

        let column = MesherSnapshot::capture_column(&c, &world);
        assert_eq!(column.mesh_size, [16, 256, 16]);
        assert_eq!(column.size, [18, 258, 18]);
        assert_eq!(column.chunk_pos(), pos);
        assert_eq!(column.blocks.len(), 18 * 258 * 18);
        assert_eq!(column.sky_light.len(), 18 * 258 * 18);
        assert_eq!(column.block_light.len(), 18 * 258 * 18);
        assert_eq!(column.biomes.len(), 18 * 18);
        // 83,592 cells x (2B block + 1B sky + 1B block light) + 324B biomes.
        assert_eq!(column.byte_len(), 334_692);

        let section = MesherSnapshot::capture_section(&c, &world, 4);
        assert_eq!(section.mesh_size, [16, 16, 16]);
        assert_eq!(section.size, [18, 18, 18]);
        assert_eq!(section.mesh_origin, [pos.x * 16, 64, pos.z * 16]);
        assert_eq!(section.blocks.len(), 18 * 18 * 18);
        // 5,832 cells x 4B + 324B biomes.
        assert_eq!(section.byte_len(), 23_652);
        assert_eq!(
            MeshJobKey::from_snapshot(&section),
            MeshJobKey::section(pos, 4)
        );
        assert_eq!(MeshJobKey::from_snapshot(&column), MeshJobKey::column(pos));
    }

    #[test]
    fn worker_result_bit_identical_to_direct_mesh() {
        let pos = ChunkPos::new(2, -3);
        let c = rich_chunk(pos, 7);
        let world = VarWorld { chunk: c.clone() };
        let atlas = test_atlas();
        let opts = RenderOpts::default();
        let direct_column = mesh_chunk_with_models(&c, &world, &opts, &atlas, None);
        let direct_section1 = mesh_section(&c, &world, 1, &opts, &atlas, None);
        assert!(direct_column.total_quads() > 100, "rich chunk must mesh");

        let pool = MeshWorkerPool::new(1, context(atlas));
        assert_eq!(pool.worker_count(), 1);
        let column_id = pool.submit_column(&c, &world);
        let section_id = pool.submit_section(&c, &world, 1);
        // Same chunk, different keys: neither supersedes the other.
        assert_eq!(column_id.pos(), pos);
        assert_eq!(section_id.pos(), pos);
        assert_eq!(column_id.generation(), 1);
        assert_eq!(section_id.generation(), 1);
        assert!(section_id.seq() > column_id.seq());

        let results = collect_until(&pool, 2, Duration::from_secs(30));
        assert_eq!(results.len(), 2);
        for (rpos, token, mesh) in &results {
            assert_eq!(*rpos, pos);
            assert_eq!(token.pos(), pos);
            assert!(pool.is_current(*token));
            if token.key == MeshJobKey::column(pos) {
                assert_eq!(*mesh, direct_column, "column mesh must be bit-identical");
            } else if token.key == MeshJobKey::section(pos, 1) {
                assert_eq!(*mesh, direct_section1, "section mesh must be bit-identical");
            } else {
                panic!("unexpected job key {:?}", token.key);
            }
        }
        assert_eq!(pool.pending_count(), 0);
        assert_eq!(pool.stats().delivered, 2);
        assert_eq!(pool.stats().submitted, 2);
    }

    #[test]
    fn stale_generation_dropped_on_resubmit_and_invalidate() {
        let pos = ChunkPos::new(0, 0);
        let mut a = rich_chunk(pos, 0);
        let world_a = VarWorld { chunk: a.clone() };
        a.set(4, 50, 4, BlockState::new(BlockId::new(1), 0))
            .unwrap();
        let world_b = VarWorld { chunk: a.clone() };
        let atlas = test_atlas();
        let opts = RenderOpts::default();
        let direct_b = mesh_chunk_with_models(&a, &world_b, &opts, &atlas, None);

        let pool = MeshWorkerPool::new(2, context(atlas));
        let key = MeshJobKey::column(pos);
        let id_a = pool.submit(MesherSnapshot::capture_column(&a, &world_a));
        let id_b = pool.submit(MesherSnapshot::capture_column(&a, &world_b));
        assert_eq!(id_a.generation(), 1);
        assert_eq!(id_b.generation(), 2);
        assert!(!pool.is_current(id_a.token()));
        assert!(pool.is_current(id_b.token()));

        let got = drain_until_idle(&pool, Duration::from_secs(30));
        assert_eq!(got.len(), 1, "only the current generation is delivered");
        assert_eq!(got[0].0, pos);
        assert_eq!(got[0].1, id_b.token());
        assert_eq!(got[0].2, direct_b);
        assert_eq!(pool.stats().delivered, 1);
        assert_eq!(pool.stats().dropped_stale, 1);

        // Invalidation before collection drops the in-flight job.
        let id_c = pool.submit(MesherSnapshot::capture_column(&a, &world_b));
        assert_eq!(id_c.generation(), 3);
        let token = pool.invalidate_key(key);
        assert_eq!(token.generation(), 4);
        assert_eq!(pool.current_generation(key), 4);
        let got = drain_until_idle(&pool, Duration::from_secs(30));
        assert!(got.is_empty(), "invalidated job must not be delivered");
        assert_eq!(pool.stats().dropped_stale, 2);

        // Chunk-wide invalidation bumps every known key of the chunk.
        let section_key = MeshJobKey::section(pos, 2);
        let id_s = pool.submit_section(&a, &world_b, 2);
        assert_eq!(id_s.generation(), 1);
        assert_eq!(pool.invalidate_chunk(pos), 2);
        assert_eq!(pool.current_generation(key), 5);
        assert_eq!(pool.current_generation(section_key), 2);
        let got = drain_until_idle(&pool, Duration::from_secs(30));
        assert!(got.is_empty());
        // Column key was only bumped (no outstanding column job to drop);
        // the section job is the third stale drop.
        assert_eq!(pool.stats().dropped_stale, 3);
    }

    #[test]
    fn panic_job_is_dropped_and_pool_survives() {
        let pos = ChunkPos::new(1, 1);
        let c = rich_chunk(pos, 3);
        let world = VarWorld { chunk: c.clone() };
        let atlas = test_atlas();
        let opts = RenderOpts::default();
        let direct = mesh_chunk_with_models(&c, &world, &opts, &atlas, None);

        let pool = MeshWorkerPool::new(1, context(atlas));
        // Malformed snapshot: stored arrays far shorter than the
        // recorded size promises, so meshing panics on indexing.
        let mut bad = MesherSnapshot::capture_column(&c, &world);
        bad.blocks.truncate(4);
        bad.sky_light.truncate(4);
        bad.block_light.truncate(4);
        let _bad_id = pool.submit(bad);
        let got = drain_until_idle(&pool, Duration::from_secs(30));
        assert!(got.is_empty(), "panicked job delivers nothing");
        assert_eq!(pool.stats().dropped_panic, 1);
        assert_eq!(pool.pending_count(), 0);

        // The same worker (single-worker pool) meshes the next job.
        let good_id = pool.submit_column(&c, &world);
        assert_eq!(good_id.generation(), 2);
        let got = collect_until(&pool, 1, Duration::from_secs(30));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].2, direct);
        assert_eq!(pool.stats().delivered, 1);
    }

    #[test]
    fn concurrent_twenty_chunks_all_bit_identical() {
        let atlas = test_atlas();
        let opts = RenderOpts::default();
        let mut snaps: Vec<(ChunkPos, MesherSnapshot)> = Vec::new();
        let mut expected: HashMap<ChunkPos, MeshedChunk> = HashMap::new();
        for i in 0..20i32 {
            let pos = ChunkPos::new(i - 10, (i * 3) % 7 - 3);
            let c = rich_chunk(pos, i as u32 + 1);
            let world = VarWorld { chunk: c.clone() };
            expected.insert(pos, mesh_chunk_with_models(&c, &world, &opts, &atlas, None));
            snaps.push((pos, MesherSnapshot::capture_column(&c, &world)));
        }

        let pool = MeshWorkerPool::new(2, context(atlas));
        let mut ids = Vec::new();
        for (_pos, snap) in snaps {
            ids.push(pool.submit(snap));
        }
        assert_eq!(pool.stats().submitted, 20);

        let results = collect_until(&pool, 20, Duration::from_secs(60));
        assert_eq!(results.len(), 20);
        let mut by_pos: HashMap<ChunkPos, MeshedChunk> = HashMap::new();
        for (pos, token, mesh) in results {
            assert_eq!(token.pos(), pos);
            assert_eq!(token.key, MeshJobKey::column(pos));
            assert_eq!(token.generation(), 1);
            assert!(
                by_pos.insert(pos, mesh).is_none(),
                "duplicate result for {pos:?}"
            );
        }
        assert_eq!(by_pos.len(), 20);
        for (pos, want) in &expected {
            assert_eq!(by_pos.get(pos), Some(want), "chunk {pos:?} bit-identical");
        }
        assert_eq!(pool.pending_count(), 0);
        assert_eq!(pool.stats().delivered, 20);
        assert!(ids.iter().all(|id| id.generation() == 1));
    }

    #[test]
    fn shutdown_is_prompt_and_pool_stops_accepting() {
        let pos = ChunkPos::new(0, 0);
        let c = rich_chunk(pos, 1);
        let world = VarWorld { chunk: c.clone() };
        let mut pool = MeshWorkerPool::new(2, context(test_atlas()));
        for _ in 0..4 {
            pool.submit_column(&c, &world);
        }
        let started = Instant::now();
        pool.close();
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "close must not hang"
        );
        assert!(pool.is_shutdown());
        // Completed-before-shutdown results, if any, are still
        // collectable exactly once; polling after draining the
        // channel must terminate with nothing pending.
        let _ = pool.poll_results();
        assert_eq!(pool.pending_count(), 0);
        assert_eq!(pool.worker_count(), 2);
    }

    #[test]
    #[should_panic(expected = "shut-down")]
    fn submit_after_close_panics() {
        let c = Chunk::new(ChunkPos::new(0, 0));
        let world = VarWorld { chunk: c.clone() };
        let mut pool = MeshWorkerPool::new(1, context(test_atlas()));
        pool.close();
        let _ = pool.submit_column(&c, &world);
    }

    #[test]
    fn dropping_pool_with_queued_work_does_not_hang() {
        let pos = ChunkPos::new(5, 5);
        let c = rich_chunk(pos, 11);
        let world = VarWorld { chunk: c.clone() };
        let started = Instant::now();
        {
            let pool = MeshWorkerPool::new(2, context(test_atlas()));
            for _ in 0..8 {
                pool.submit_column(&c, &world);
            }
            // Drop with work queued/running: joins must finish.
        }
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    /// Terrain-heavy chunk for the timing comparison: a full
    /// stone/dirt/grass surface with per-column height variation,
    /// a water pond and border clutter.
    fn terrain_chunk(pos: ChunkPos, seed: u32) -> Chunk {
        let mut c = Chunk::new(pos);
        let stone = BlockState::new(BlockId::new(1), 0);
        let dirt = BlockState::new(BlockId::new(3), 0);
        let grass = BlockState::new(BlockId::new(2), 0);
        for x in 0..16u8 {
            for z in 0..16u8 {
                let h = 60 + ((x as u32 * 7 + z as u32 * 13 + seed * 31) % 5) as u16;
                for y in (h - 3)..h {
                    c.set(
                        x,
                        y,
                        z,
                        if y == h - 1 {
                            grass
                        } else if y == h - 2 {
                            dirt
                        } else {
                            stone
                        },
                    )
                    .unwrap();
                }
            }
        }
        // Water pond and border clutter.
        for x in 4..8u8 {
            for z in 4..8u8 {
                c.set(x, 64, z, BlockState::new(BlockId::new(8), 0))
                    .unwrap();
            }
        }
        c.set(0, 66, 0, BlockState::new(BlockId::new(20), 0))
            .unwrap();
        c.set(15, 66, 15, stone).unwrap();
        c.set(8, 67, 8, BlockState::new(BlockId::new(18), 0))
            .unwrap();
        c
    }

    #[test]
    fn bench_parallel_vs_sequential_sixteen_chunks() {
        let atlas = test_atlas();
        let opts = RenderOpts::default();
        let mut snaps: Vec<MesherSnapshot> = Vec::new();
        for i in 0..16i32 {
            let pos = ChunkPos::new(i, -i);
            let c = terrain_chunk(pos, i as u32);
            let world = VarWorld { chunk: c.clone() };
            snaps.push(MesherSnapshot::capture_column(&c, &world));
        }

        // Warmup: one direct mesh and one pooled mesh.
        let _ = mesh_section_snapshot(&snaps[0], &opts, &atlas, None);

        // Sequential baseline over the same snapshots.
        let seq_start = Instant::now();
        let mut sequential: HashMap<ChunkPos, MeshedChunk> = HashMap::new();
        for snap in &snaps {
            let mesh = mesh_section_snapshot(snap, &opts, &atlas, None);
            sequential.insert(snap.chunk_pos(), mesh);
        }
        let seq_ms = seq_start.elapsed().as_secs_f64() * 1000.0;

        // Parallel: two explicit workers (the calling thread only
        // submits and polls), so at most two cores mesh at once.
        let pool = MeshWorkerPool::new(2, context(atlas));
        let par_start = Instant::now();
        for snap in &snaps {
            pool.submit(snap.clone());
        }
        let mut parallel: HashMap<ChunkPos, MeshedChunk> = HashMap::new();
        let deadline = par_start + Duration::from_secs(120);
        while parallel.len() < snaps.len() {
            for (pos, _token, mesh) in pool.poll_results() {
                parallel.insert(pos, mesh);
            }
            assert!(
                Instant::now() <= deadline,
                "parallel collection timed out ({} left, pending {})",
                snaps.len() - parallel.len(),
                pool.pending_count()
            );
            if parallel.len() < snaps.len() {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        let par_ms = par_start.elapsed().as_secs_f64() * 1000.0;

        eprintln!(
            "bench16 sequential={seq_ms:.2}ms parallel2={par_ms:.2}ms \
             speedup={:.2}x (per-chunk seq {:.2}ms)",
            seq_ms / par_ms.max(f64::MIN_POSITIVE),
            seq_ms / 16.0
        );
        assert_eq!(
            parallel, sequential,
            "parallel meshes must match sequential"
        );
        assert_eq!(pool.stats().delivered, 16);
    }
}
