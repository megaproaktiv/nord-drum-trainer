use midir::{Ignore, MidiInput, MidiInputConnection};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Instant;

#[derive(Clone, Copy, Debug)]
pub struct MidiEvent {
    pub note: u8,
    pub vel: u8,
    pub channel: u8,
    pub at: Instant,
}

pub struct MidiIn {
    conn: Option<MidiInputConnection<()>>,
    pub rx: Receiver<MidiEvent>,
    tx: Sender<MidiEvent>,
    pub port_name: Option<String>,
    pub error: Option<String>,
}

pub fn list_ports() -> Vec<String> {
    let Ok(input) = MidiInput::new("NordDrum Trainer list") else {
        return Vec::new();
    };
    input
        .ports()
        .iter()
        .filter_map(|p| input.port_name(p).ok())
        .collect()
}

impl MidiIn {
    pub fn new() -> MidiIn {
        let (tx, rx) = channel();
        MidiIn { conn: None, rx, tx, port_name: None, error: None }
    }

    pub fn connected(&self) -> bool {
        self.conn.is_some()
    }

    pub fn disconnect(&mut self) {
        if let Some(c) = self.conn.take() {
            c.close();
        }
        self.port_name = None;
    }

    pub fn connect(&mut self, name: &str) {
        self.disconnect();
        let mut input = match MidiInput::new("NordDrum Trainer") {
            Ok(i) => i,
            Err(e) => {
                self.error = Some(e.to_string());
                return;
            }
        };
        input.ignore(Ignore::All);
        let ports = input.ports();
        let Some(port) = ports
            .iter()
            .find(|p| input.port_name(p).map(|n| n == name).unwrap_or(false))
        else {
            self.error = Some(format!("MIDI input '{name}' not found"));
            return;
        };
        let tx = self.tx.clone();
        match input.connect(
            port,
            "nd-in",
            move |_stamp, msg, _| {
                if msg.len() >= 3 {
                    let status = msg[0] & 0xF0;
                    if status == 0x90 && msg[2] > 0 {
                        let _ = tx.send(MidiEvent {
                            note: msg[1],
                            vel: msg[2],
                            channel: (msg[0] & 0x0F) + 1,
                            at: Instant::now(),
                        });
                    }
                }
            },
            (),
        ) {
            Ok(c) => {
                self.conn = Some(c);
                self.port_name = Some(name.to_string());
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }
}
