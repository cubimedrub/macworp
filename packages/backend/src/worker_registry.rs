use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
    time::{Duration, Instant},
};

use macworp_core::{
    runtime_status::{RuntimeProbe, RuntimeProblem},
    workflow_configuration::{container_runtimes::EngineRuntimes, engine::Engine},
};

use crate::configuration::Configuration;

/// What a worker announced and when
struct Entry {
    /// What the worker offers: engines with the runtimes it can start them on
    capabilities: Vec<EngineRuntimes>,
    /// What the worker found out about each container runtime at start
    probes: Vec<RuntimeProbe>,
    last_seen: Instant,
}

/// Workers that announced themselves, kept in memory: after a backend restart the workers
/// announce again within their interval. Assumes a single backend instance.
#[derive(Default)]
pub struct WorkerRegistry {
    workers: Mutex<HashMap<String, Entry>>,
}

impl WorkerRegistry {
    /// How long an announcement stays valid (the lease time, so a worker that lost its lease is
    /// also gone from the registry).
    pub fn ttl(&self, config: &Configuration) -> Duration {
        Duration::from_secs(u64::from(config.worker_lease_seconds()))
    }

    /// Records (or refreshes) the announcement of `worker`.
    ///
    /// # Arguments
    /// * `worker` - identity of the worker process, `username/worker_name`
    /// * `engines` - engines it can run
    /// * `now` - time of the announcement
    pub fn announce(&self, worker: &str, engines: Vec<Engine>, now: Instant) {
        self.announce_with(
            worker,
            EngineRuntimes::any_runtime(&engines),
            Vec::new(),
            now,
        );
    }

    /// Like [`Self::announce`], with the runtimes the worker offers per engine.
    ///
    /// # Arguments
    /// * `worker` - identity of the worker process, `username/worker_name`
    /// * `capabilities` - engines with the runtimes it can start them on
    /// * `probes` - what it found out about each container runtime at start
    /// * `now` - time of the announcement
    pub fn announce_with(
        &self,
        worker: &str,
        capabilities: Vec<EngineRuntimes>,
        probes: Vec<RuntimeProbe>,
        now: Instant,
    ) {
        let mut workers = self.workers.lock().expect("worker registry poisoned");
        workers.insert(
            worker.to_string(),
            Entry {
                capabilities,
                probes,
                last_seen: now,
            },
        );
    }

    /// Runtimes that are installed but not answering on the workers announced less than `ttl`
    /// before `now`, with the number of workers; also forgets the others. Workers that sent no
    /// probes (older ones) report nothing.
    ///
    /// # Arguments
    /// * `now` - the time to measure from
    /// * `ttl` - how long an announcement stays valid
    pub fn live_problems(&self, now: Instant, ttl: Duration) -> Vec<RuntimeProblem> {
        let mut workers = self.workers.lock().expect("worker registry poisoned");
        workers.retain(|_, entry| now.saturating_duration_since(entry.last_seen) < ttl);
        RuntimeProblem::aggregate(workers.values().map(|entry| entry.probes.as_slice()))
    }

    /// What all workers announced less than `ttl` before `now` offer together; also forgets the
    /// others.
    ///
    /// # Arguments
    /// * `now` - the time to measure from
    /// * `ttl` - how long an announcement stays valid
    pub fn live_capabilities(&self, now: Instant, ttl: Duration) -> Vec<EngineRuntimes> {
        let mut workers = self.workers.lock().expect("worker registry poisoned");
        workers.retain(|_, entry| now.saturating_duration_since(entry.last_seen) < ttl);
        workers
            .values()
            .flat_map(|entry| entry.capabilities.iter().cloned())
            .collect()
    }

    /// Engines of all workers announced less than `ttl` before `now`; also forgets the others.
    pub fn live_engines(&self, now: Instant, ttl: Duration) -> HashSet<Engine> {
        let mut workers = self.workers.lock().expect("worker registry poisoned");
        workers.retain(|_, entry| now.saturating_duration_since(entry.last_seen) < ttl);
        workers
            .values()
            .flat_map(|entry| &entry.capabilities)
            .filter(|offer| !offer.runtimes.is_empty())
            .map(|offer| offer.engine.clone())
            .collect()
    }

    /// Number of workers announced less than `ttl` before `now`.
    pub fn online(&self, now: Instant, ttl: Duration) -> usize {
        let workers = self.workers.lock().expect("worker registry poisoned");
        workers
            .values()
            .filter(|entry| now.saturating_duration_since(entry.last_seen) < ttl)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TTL: Duration = Duration::from_secs(30);

    /// Problems come from the probes of live workers only: a worker that stops announcing, or
    /// one that never sent probes, adds none.
    #[test]
    fn problems_follow_live_probes() {
        use macworp_core::{
            runtime_status::RuntimeState,
            workflow_configuration::container_runtimes::ContainerRuntimeName,
        };
        let registry = WorkerRegistry::default();
        let start = Instant::now();
        let probe = |state| {
            vec![RuntimeProbe {
                runtime: ContainerRuntimeName::Podman,
                state,
            }]
        };
        registry.announce_with("w/a", vec![], probe(RuntimeState::Unreachable), start);
        registry.announce_with("w/b", vec![], probe(RuntimeState::Usable), start);
        registry.announce("w/old", vec![Engine::Nextflow], start);
        assert_eq!(
            registry.live_problems(start, TTL),
            [RuntimeProblem {
                runtime: ContainerRuntimeName::Podman,
                workers: 1
            }]
        );
        assert!(registry.live_problems(start + TTL * 2, TTL).is_empty());
    }

    /// Live capabilities keep the runtimes per engine and drop workers that stopped announcing.
    #[test]
    fn capabilities_keep_runtimes_and_expire() {
        use macworp_core::workflow_configuration::container_runtimes::ContainerRuntimeName;
        let registry = WorkerRegistry::default();
        let start = Instant::now();
        let podman_nextflow = vec![EngineRuntimes {
            engine: Engine::Nextflow,
            runtimes: vec![ContainerRuntimeName::Podman],
        }];
        registry.announce_with("w/a", podman_nextflow.clone(), Vec::new(), start);
        assert_eq!(registry.live_capabilities(start, TTL), podman_nextflow);
        assert!(
            registry
                .live_engines(start, TTL)
                .contains(&Engine::Nextflow)
        );
        assert!(registry.live_capabilities(start + TTL * 2, TTL).is_empty());
    }

    #[test]
    fn union_of_live_workers() {
        let registry = WorkerRegistry::default();
        let start = Instant::now();
        registry.announce("w/a", vec![Engine::Nextflow], start);
        registry.announce("w/b", vec![Engine::Container], start);
        let engines = registry.live_engines(start, TTL);
        assert_eq!(
            engines,
            HashSet::from([Engine::Nextflow, Engine::Container])
        );
        assert_eq!(registry.online(start, TTL), 2);
    }

    #[test]
    fn announcements_expire_and_refresh() {
        let registry = WorkerRegistry::default();
        let start = Instant::now();
        registry.announce("w/a", vec![Engine::Nextflow], start);
        let later = start + TTL;
        assert_eq!(registry.online(later, TTL), 0);
        assert!(registry.live_engines(later, TTL).is_empty());

        registry.announce("w/a", vec![Engine::Snakemake], later);
        assert_eq!(
            registry.live_engines(later, TTL),
            HashSet::from([Engine::Snakemake])
        );
    }
}
