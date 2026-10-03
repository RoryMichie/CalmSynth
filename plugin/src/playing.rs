//! Keys a controller's client plays on the instance, such as the command line previewing a
//! patch: sent by the editing side, and played by the audio thread at their times, counted from
//! the sample it took them up at, beside the host's notes.

use std::collections::VecDeque;

use calmsynth_engine::{Event, Played};

/// How many keys may wait to be played; a request for more is refused.
pub const MOST_WAITING: usize = 8192;

/// What the editing side sends the audio thread to play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToPlay {
    /// A key pressed or released so many seconds after the audio thread takes it up.
    Note { seconds: f64, played: Played },
    /// Forget what waits, and release every key held.
    Stop,
}

/// The keys waiting to be played, in order of their samples, and which are held down, and
/// whether the pedal is. Its room is made when the plugin is activated, and it never grows on
/// the audio thread.
pub struct Schedule {
    /// Each key and the sample of the stream it is played at, in order.
    waiting: VecDeque<(u64, Played)>,
    held: [bool; 128],
    pedal: bool,
    /// The sample of the stream the next block begins at.
    clock: u64,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            waiting: VecDeque::with_capacity(MOST_WAITING),
            held: [false; 128],
            pedal: false,
            clock: 0,
        }
    }
}

impl Schedule {
    /// Takes up what was sent, before the block is made.
    pub fn take(&mut self, sent: ToPlay, sample_rate: f64, played: &mut Vec<Event>, most: usize) {
        match sent {
            ToPlay::Note { seconds, played: key } => {
                if self.waiting.len() == MOST_WAITING {
                    return;
                }
                let at = self.clock + (seconds.max(0.0) * sample_rate).round() as u64;
                // After everything at the same sample, so keys keep the order they were sent in.
                let place = self.waiting.partition_point(|&(other, _)| other <= at);
                self.waiting.insert(place, (at, key));
            }
            ToPlay::Stop => {
                self.waiting.clear();
                for key in 0..128u8 {
                    if std::mem::take(&mut self.held[usize::from(key)]) && played.len() < most {
                        played.push(Event {
                            at: 0,
                            played: Played::Released { key },
                        });
                    }
                }
                // The pedal a client pressed comes up too, so the releases are heard.
                if std::mem::take(&mut self.pedal) && played.len() < most {
                    played.push(Event {
                        at: 0,
                        played: Played::Pedal { down: false },
                    });
                }
            }
        }
    }

    /// Adds what falls in a block of `length` samples to what the block plays, and moves the
    /// clock past it.
    pub fn due(&mut self, length: usize, played: &mut Vec<Event>, most: usize) {
        let end = self.clock + length as u64;
        while let Some(&(at, key)) = self.waiting.front() {
            if at >= end || played.len() == most {
                break;
            }
            self.waiting.pop_front();
            match key {
                Played::Pressed { key, .. } => self.held[usize::from(key & 0x7F)] = true,
                Played::Released { key } => self.held[usize::from(key & 0x7F)] = false,
                Played::Pedal { down } => self.pedal = down,
                _ => {}
            }
            played.push(Event {
                at: (at - self.clock) as usize,
                played: key,
            });
        }
        self.clock = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(seconds: f64, played: Played) -> ToPlay {
        ToPlay::Note { seconds, played }
    }

    #[test]
    fn keys_are_played_at_their_samples_from_when_they_were_taken_up() {
        let mut schedule = Schedule::default();
        let mut played = Vec::new();
        schedule.due(100, &mut played, 64);
        let press = Played::Pressed {
            key: 60,
            velocity: 0.5,
        };
        let release = Played::Released { key: 60 };
        // Sent out of order: taken up at sample 100, so due at 110 and 250.
        schedule.take(note(0.15, release), 1000.0, &mut played, 64);
        schedule.take(note(0.01, press), 1000.0, &mut played, 64);
        schedule.due(100, &mut played, 64);
        assert_eq!(played, [Event { at: 10, played: press }]);
        played.clear();
        schedule.due(100, &mut played, 64);
        assert_eq!(played, [Event { at: 50, played: release }]);
        played.clear();
        schedule.due(100, &mut played, 64);
        assert!(played.is_empty());
    }

    #[test]
    fn stopping_forgets_what_waits_and_releases_what_is_held() {
        let mut schedule = Schedule::default();
        let mut played = Vec::new();
        for key in [60, 64] {
            schedule.take(note(0.0, Played::Pressed { key, velocity: 1.0 }), 1000.0, &mut played, 64);
        }
        schedule.take(note(1.0, Played::Released { key: 60 }), 1000.0, &mut played, 64);
        schedule.due(10, &mut played, 64);
        played.clear();
        schedule.take(ToPlay::Stop, 1000.0, &mut played, 64);
        assert_eq!(
            played,
            [60, 64].map(|key| Event {
                at: 0,
                played: Played::Released { key }
            })
        );
        played.clear();
        schedule.due(2000, &mut played, 64);
        assert!(played.is_empty(), "the release that waited is forgotten");
    }
}
