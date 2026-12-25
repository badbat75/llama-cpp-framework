//! GM2: the sensors the observer's sampler reads on threads of their own
//! (ARCHITECTURE.md "GPU use, temperatures and the 5-minute charts", (2)).

#[cfg(not(windows))]
use pai_core::node_sensors::{
    card_pace, is_amdgpu, read_card, read_cpu_temp, read_ram_temp, BUSY_NO_SOURCE,
};
use pai_core::node_sensors::{
    CardReading, BUSY_READ_FAILED, CARD_IDLE, SENSOR_PENDING, TEMP_NO_SOURCE, TEMP_READ_FAILED,
};
use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The period the CPU's and the RAM modules' temperatures are read at, on
/// Windows the cards' too.
const PERIOD: Duration = Duration::from_secs(5);
/// How long a reading stands with no newer one.
const STANDS: Duration = Duration::from_secs(20);

/// One source, read by one thread at a time.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Source {
    /// An amdgpu card, by its PCI address.
    Card(String),
    Cpu,
    Ram,
}

/// What a read of a source answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reading {
    Card(CardReading),
    Temp(Result<u32, &'static str>),
}

/// The read of one source under the root, a seam a test blocks or panics in.
pub type SensorReader = Arc<dyn Fn(&Path, &Source) -> Reading + Send + Sync>;

/// Time on a monotonic clock, from any fixed origin.
pub type Clock = Arc<dyn Fn() -> Duration + Send + Sync>;

/// The readings that stand at a step, `cards` in the order asked.
#[derive(Debug)]
pub struct Standing {
    pub cards: Vec<CardReading>,
    pub cpu: Result<u32, &'static str>,
    pub ram: Result<u32, &'static str>,
}

#[derive(Default)]
struct Slot {
    /// When the last read started.
    started: Option<Duration>,
    /// The read in flight.
    pending: Option<Receiver<Reading>>,
    /// The last finished reading.
    last: Option<Reading>,
    /// When `last` finished, or the first read started with none finished.
    since: Option<Duration>,
}

/// The sources' reads: a step never waits on one.
pub struct Sensors {
    read: SensorReader,
    clock: Clock,
    slots: HashMap<Source, Slot>,
}

impl Sensors {
    pub fn new(read: SensorReader, clock: Clock) -> Self {
        Sensors {
            read,
            clock,
            slots: HashMap::new(),
        }
    }

    /// The readers of `pai_core::node_sensors`, on Windows `node_windows`,
    /// which has none for the CPU and the RAM, on the monotonic clock.
    pub fn system() -> Self {
        #[cfg(windows)]
        let read: SensorReader = Arc::new(|_, source| match source {
            Source::Card(pci) => Reading::Card(pai_core::node_windows::read_card(pci)),
            Source::Cpu | Source::Ram => Reading::Temp(Err(TEMP_NO_SOURCE)),
        });
        #[cfg(not(windows))]
        let read: SensorReader = Arc::new(|root, source| match source {
            Source::Card(pci) => Reading::Card(read_card(root, pci)),
            Source::Cpu => Reading::Temp(read_cpu_temp(root)),
            Source::Ram => Reading::Temp(read_ram_temp(root)),
        });
        let origin = Instant::now();
        Self::new(read, Arc::new(move || origin.elapsed()))
    }

    /// Takes the finished reads, starts the due ones and answers what stands.
    pub fn step<'a>(&mut self, root: &Path, cards: impl Iterator<Item = &'a str>) -> Standing {
        let cards = cards
            .map(|pci| {
                #[cfg(not(windows))]
                if !is_amdgpu(root, pci) {
                    return CardReading::none(BUSY_NO_SOURCE, TEMP_NO_SOURCE);
                }
                #[cfg(not(windows))]
                let pace = card_pace(root, pci);
                // Every driver answers there, and none says a card sleeps.
                #[cfg(windows)]
                let pace = Some(PERIOD);
                match self.poll(root, Source::Card(pci.to_string()), pace) {
                    Ok(Reading::Card(reading)) => reading,
                    Ok(Reading::Temp(_)) => CardReading::none(BUSY_READ_FAILED, TEMP_READ_FAILED),
                    Err(reason) => CardReading::none(reason, reason),
                }
            })
            .collect();
        let mut temp = |source| match self.poll(root, source, Some(PERIOD)) {
            Ok(Reading::Temp(temp)) => temp,
            Ok(Reading::Card(_)) => Err(TEMP_READ_FAILED),
            Err(reason) => Err(reason),
        };
        Standing {
            cards,
            cpu: temp(Source::Cpu),
            ram: temp(Source::Ram),
        }
    }

    /// The reading of `source` that stands, or why none does; `pace` of `None`
    /// starts no read and drops the last one.
    fn poll(
        &mut self,
        root: &Path,
        source: Source,
        pace: Option<Duration>,
    ) -> Result<Reading, &'static str> {
        let now = (self.clock)();
        let slot = self.slots.entry(source.clone()).or_default();
        if let Some(pending) = &slot.pending {
            match pending.try_recv() {
                Ok(reading) => {
                    slot.last = Some(reading);
                    slot.since = Some(now);
                    slot.pending = None;
                }
                // The read panicked.
                Err(TryRecvError::Disconnected) => {
                    slot.last = Some(failed(&source));
                    slot.since = Some(now);
                    slot.pending = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let Some(pace) = pace else {
            slot.last = None;
            slot.since = None;
            return Err(CARD_IDLE);
        };
        // A read stuck across a sleep counts from the pace's return.
        if slot.pending.is_some() {
            slot.since.get_or_insert(now);
        }
        let due = slot.started.is_none_or(|at| now.saturating_sub(at) >= pace);
        if slot.pending.is_none() && due {
            slot.started = Some(now);
            slot.since.get_or_insert(now);
            let (tx, rx) = mpsc::channel();
            let read = self.read.clone();
            let root = root.to_path_buf();
            let asked = source.clone();
            let spawned = std::thread::Builder::new().spawn(move || {
                let _ = tx.send(read(&root, &asked));
            });
            match spawned {
                Ok(_) => slot.pending = Some(rx),
                Err(_) => slot.last = Some(failed(&source)),
            }
        }
        if slot.since.is_some_and(|at| now.saturating_sub(at) > STANDS) {
            return Ok(failed(&source));
        }
        slot.last.clone().ok_or(SENSOR_PENDING)
    }
}

/// A read that did not finish.
fn failed(source: &Source) -> Reading {
    match source {
        Source::Card(_) => Reading::Card(CardReading::none(BUSY_READ_FAILED, TEMP_READ_FAILED)),
        Source::Cpu | Source::Ram => Reading::Temp(Err(TEMP_READ_FAILED)),
    }
}
