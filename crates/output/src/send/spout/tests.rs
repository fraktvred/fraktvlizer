//! Spout's tests: the list of names as Spout reads and writes it, and a receiver made the way
//! Spout's own receive (list, info map, the shared texture opened on a device of its own) that
//! sees our frames. Needs a GPU with Direct3D 11; skipped without one.

use super::*;
use std::time::Instant;
use windows::Win32::Graphics::Direct3D11::{D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_USAGE_STAGING};

#[test]
fn the_list_reads_to_the_first_empty_name_and_writes_sorted() {
    let mut bytes = vec![0xAAu8; NAME_ROOM * 4];
    let names: BTreeSet<Vec<u8>> = [b"Resolume".to_vec(), b"Arena".to_vec()].into();
    write_names(&names, &mut bytes, 4);
    assert_eq!(&bytes[..6], b"Arena\0", "sorted, as Spout's std::set");
    assert_eq!(&bytes[NAME_ROOM..NAME_ROOM + 9], b"Resolume\0");
    assert_eq!(bytes[2 * NAME_ROOM], 0, "the list ends with an empty name");
    assert_eq!(read_names(&bytes, 4), names);
    // a full list has no empty name after it, and nothing past `most` is read
    let full: BTreeSet<Vec<u8>> = (0..4).map(|i| format!("S{i}").into_bytes()).collect();
    write_names(&full, &mut bytes, 4);
    assert_eq!(read_names(&bytes, 4), full);
    assert_eq!(read_names(&bytes, 2).len(), 2);
}

#[test]
fn names_fit_spouts_room() {
    assert_eq!(spout_name("  Main  "), "Main");
    assert_eq!(spout_name(""), "Fraktvlizer");
    assert_eq!(spout_name("a\0b"), "a b");
    let long = "é".repeat(200);
    let name = spout_name(&long);
    assert!(name.len() < NAME_ROOM && name.chars().all(|c| c == 'é'));
}

#[test]
fn the_info_is_spouts_layout() {
    let info = info_bytes(0x1234, (1920, 1080));
    let word = |i: usize| u32::from_le_bytes(info[i * 4..i * 4 + 4].try_into().unwrap());
    assert_eq!((word(0), word(1), word(2), word(3), word(4)), (0x1234, 1920, 1080, 87, 0));
    assert_eq!(&info[INFO_SIZE - 4..], &[0, 0, 0, 0], "partnerId: a GPU sender");
}

/// What a Spout receiver finds of a sender.
struct Found {
    listed: bool,
    active: bool,
    size: (u32, u32),
    format: u32,
    /// The pixel at the frame's centre, BGRA.
    centre: [u8; 4],
}

/// Looks for `name` as a Spout receiver does, on a D3D11 device of its own.
fn receive(device: &ID3D11Device, context: &ID3D11DeviceContext, name: &str) -> Option<Found> {
    let names = Shared::open("SpoutSenderNames")?;
    let listed = read_names(names.lock()?.bytes(), names.size / NAME_ROOM).contains(name.as_bytes());
    let active = Shared::open("ActiveSenderName")
        .and_then(|map| Some(map.lock()?.bytes().split(|&b| b == 0).next()? == name.as_bytes()))
        .unwrap_or(false);
    let info = Shared::open(name)?;
    let words: Vec<u32> = info.lock()?.bytes()[..20].chunks(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect();
    let (handle, size, format) = (words[0], (words[1], words[2]), words[3]);
    let access = named_mutex(&format!("{name}_SpoutAccessMutex")).ok()?;
    // SAFETY: the sender's handle, opened as Spout's receivers do; staging copy read once mapped
    let centre = unsafe {
        let mut shared: Option<ID3D11Texture2D> = None;
        device.OpenSharedResource(HANDLE(handle as usize as *mut c_void), &mut shared).ok()?;
        let shared = shared?;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size.0,
            Height: size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut staging = None;
        device.CreateTexture2D(&desc, None, Some(&mut staging)).ok()?;
        let staging = staging?;
        assert!(held(access));
        context.CopyResource(&staging, &shared);
        let _ = ReleaseMutex(access);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).ok()?;
        let at = (size.1 / 2) as usize * mapped.RowPitch as usize + (size.0 / 2) as usize * 4;
        let pixel = std::slice::from_raw_parts(mapped.pData.cast::<u8>().add(at), 4);
        let centre = [pixel[0], pixel[1], pixel[2], pixel[3]];
        context.Unmap(&staging, 0);
        let _ = CloseHandle(access);
        centre
    };
    Some(Found { listed, active, size, format, centre })
}

fn frame(size: (u32, u32), rgba: [u8; 4]) -> Grab {
    Grab { at: Instant::now(), size, rgba: rgba.repeat((size.0 * size.1) as usize) }
}

/// A receiver on a device of its own finds the sender listed and active, reads its frames (BGRA,
/// opaque), follows a size change, and finds nothing once the sender is gone. Two senders of one
/// name: the second is refused.
#[test]
fn a_receiver_sees_the_frames() {
    let name = format!("Fraktvlizer test {}", std::process::id());
    let Ok(mut spout) = Spout::open(&name) else {
        eprintln!("no Direct3D 11 here: skipped");
        return;
    };
    let receiver = Spout::open("receiver").unwrap();
    spout.send(&frame((64, 36), [200, 100, 50, 7])).unwrap();
    let found = receive(&receiver.device, &receiver.context, &name).expect("the sender");
    assert!(found.listed && found.active);
    assert_eq!((found.size, found.format), ((64, 36), 87));
    assert_eq!(found.centre, [50, 100, 200, 255], "BGRA, alpha full");

    spout.send(&frame((32, 16), [10, 20, 30, 255])).unwrap();
    let found = receive(&receiver.device, &receiver.context, &name).expect("the sender");
    assert_eq!((found.size, found.centre), ((32, 16), [30, 20, 10, 255]), "the new size");

    let mut twin = Spout::open(&name).unwrap();
    let refused = twin.send(&frame((32, 16), [0; 4])).unwrap_err();
    assert!(refused.contains("Another Spout sender"), "{refused}");
    drop(twin);
    assert!(receive(&receiver.device, &receiver.context, &name).is_some(), "the twin took nothing away");

    drop(spout);
    let names = Shared::open("SpoutSenderNames");
    let listed = names.as_ref().and_then(|names| Some(read_names(names.lock()?.bytes(), names.size / NAME_ROOM)));
    assert!(!listed.unwrap_or_default().contains(name.as_bytes()), "taken out of the list");
    assert!(Shared::open(&name).is_none(), "its info map is gone");
}

/// Run by hand with a Spout receiver open (Resolume: Sources › Spout; OBS with its Spout plugin;
/// Spout's demo receiver): "Fraktvlizer test" shows a gradient sliding for ten seconds.
#[test]
#[ignore]
fn a_spout_sender_for_ten_seconds() {
    let mut spout = Spout::open("Fraktvlizer test").expect("Direct3D 11");
    let (width, height) = (640u32, 360u32);
    let started = Instant::now();
    while started.elapsed().as_secs() < 10 {
        let shift = (started.elapsed().as_millis() / 8) as u32;
        let rgba: Vec<u8> = (0..height)
            .flat_map(|y| (0..width).flat_map(move |x| [((x + shift) % 256) as u8, (y * 255 / height) as u8, 160, 255]))
            .collect();
        spout.send(&Grab { at: Instant::now(), size: (width, height), rgba }).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
}
