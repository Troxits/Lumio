use serde_json::{json, Value};
use std::sync::mpsc::{self, Sender};
use tauri::{State, Window};

#[derive(Clone, Debug, PartialEq)]
struct Activity {
    client_id: String,
    details: String,
}

pub struct DiscordPresence(Sender<Option<Activity>>);

impl DiscordPresence {
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            #[cfg(windows)]
            windows::run(receiver);
            #[cfg(not(windows))]
            while receiver.recv().is_ok() {}
        });
        Self(sender)
    }
}

#[tauri::command]
pub fn discord_presence(window: Window, state: State<'_, DiscordPresence>, plugins: State<'_, crate::plugins::PluginManager>, client_id: Option<String>, details: Option<String>) -> Result<(), String> {
    if window.label() != "main" { return Err("Only the Lumio window can set Discord presence".into()); }
    let activity = match (client_id, details) {
        (Some(client_id), Some(details)) => {
            plugins.require_enabled_approved("discord-rpc")?;
            if !(17..=22).contains(&client_id.len()) || !client_id.bytes().all(|c| c.is_ascii_digit()) {
                return Err("Некорректный Discord Application ID.".into());
            }
            Some(Activity { client_id, details: details.chars().take(128).collect() })
        }
        _ => None,
    };
    let _ = state.0.send(activity);
    Ok(())
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::fs::{File, OpenOptions};
    use std::io::{self, Read, Write};
    use std::os::windows::io::AsRawHandle;
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::time::{Duration, Instant};

    #[link(name = "kernel32")]
    extern "system" {
        fn PeekNamedPipe(pipe: *mut std::ffi::c_void, buffer: *mut std::ffi::c_void, size: u32,
            read: *mut u32, available: *mut u32, remaining: *mut u32) -> i32;
    }

    fn send(pipe: &mut File, opcode: u32, value: &Value) -> io::Result<()> {
        let bytes = serde_json::to_vec(value)?;
        let mut frame = Vec::with_capacity(8 + bytes.len());
        frame.extend(opcode.to_le_bytes());
        frame.extend((bytes.len() as u32).to_le_bytes());
        frame.extend(bytes);
        pipe.write_all(&frame)
    }

    fn drain(pipe: &mut File, ready: &mut bool) -> io::Result<()> {
        loop {
            let mut available = 0;
            let mut header = [0u8; 8];
            let mut read = 0;
            let ok = unsafe { PeekNamedPipe(pipe.as_raw_handle(), header.as_mut_ptr().cast(), 8, &mut read,
                &mut available, std::ptr::null_mut()) };
            if ok == 0 { return Err(io::Error::last_os_error()); }
            if read < 8 { return Ok(()); }
            let opcode = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
            let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
            if length > 65536 { return Err(io::Error::new(io::ErrorKind::InvalidData, "Discord frame too large")); }
            if available < 8 + length { return Ok(()); }
            let mut frame = vec![0; 8 + length as usize];
            pipe.read_exact(&mut frame)?;
            let value: Value = serde_json::from_slice(&frame[8..])?;
            if opcode == 2 { return Err(io::Error::new(io::ErrorKind::BrokenPipe, "Discord closed IPC")); }
            if opcode == 3 { send(pipe, 4, &value)?; }
            if value.get("evt").and_then(Value::as_str) == Some("READY") { *ready = true; }
        }
    }

    fn connect(id: &str) -> Option<File> {
        for index in 0..10 {
            let name = format!(r"\\.\pipe\discord-ipc-{index}");
            let Ok(mut pipe) = OpenOptions::new().read(true).write(true).open(name) else { continue; };
            if send(&mut pipe, 0, &json!({"v":1,"client_id":id})).is_err() { continue; }
            let end = Instant::now() + Duration::from_secs(2);
            let mut ready = false;
            while Instant::now() < end {
                if drain(&mut pipe, &mut ready).is_err() { break; }
                if ready { return Some(pipe); }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        None
    }

    fn update(pipe: &mut File, activity: Option<&Activity>, nonce: u64) -> io::Result<()> {
        let value = activity.map(|entry| json!({
            "type": 3,
            "details": entry.details,
            "assets": {"large_image": "lumio_logo", "large_text": "Lumio"}
        })).unwrap_or(Value::Null);
        send(pipe, 1, &json!({"cmd":"SET_ACTIVITY","args":{"pid":std::process::id(),"activity":value},"nonce":nonce.to_string()}))
    }

    pub fn run(receiver: Receiver<Option<Activity>>) {
        let mut desired: Option<Activity> = None;
        let mut connection: Option<(String, File)> = None;
        let mut sent: Option<Activity> = None;
        let mut nonce = 0u64;
        let mut retry_at = Instant::now();
        loop {
            match receiver.recv_timeout(Duration::from_secs(1)) {
                Ok(value) => {
                    desired = value;
                    while let Ok(value) = receiver.try_recv() { desired = value; }
                    retry_at = Instant::now();
                }
                Err(RecvTimeoutError::Disconnected) => {
                    if let Some((_, mut pipe)) = connection.take() { let _ = update(&mut pipe, None, nonce + 1); }
                    break;
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            if connection.as_ref().is_some_and(|(id, _)| desired.as_ref().map(|value| &value.client_id) != Some(id)) {
                if let Some((_, mut pipe)) = connection.take() {
                    nonce += 1;
                    let _ = update(&mut pipe, None, nonce);
                }
                sent = None;
            }
            let Some(activity) = desired.as_ref() else { continue; };
            if connection.is_none() && Instant::now() >= retry_at {
                connection = connect(&activity.client_id).map(|pipe| (activity.client_id.clone(), pipe));
                retry_at = Instant::now() + Duration::from_secs(30);
            }
            if let Some((_, pipe)) = connection.as_mut() {
                let mut ready = true;
                let result = drain(pipe, &mut ready).and_then(|_| {
                    if sent.as_ref() != Some(activity) {
                        nonce += 1;
                        update(pipe, Some(activity), nonce)?;
                        sent = Some(activity.clone());
                    }
                    Ok(())
                });
                if result.is_err() { connection = None; sent = None; }
            }
        }
    }
}
