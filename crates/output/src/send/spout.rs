//! The Spout sender (V3, Windows only): a Send screen's frames to other Windows apps (Resolume,
//! TouchDesigner, OBS with its Spout plugin…) under the screen's name.
//!
//! Spout is a protocol, not a library this app needs: a D3D11 texture shared by its legacy handle,
//! and a few named shared memory maps that every Spout app reads. Written here from Spout2's own
//! source (`SpoutSenderNames.cpp`, `SpoutSharedMemory.cpp`, `SpoutFrameCount.cpp`,
//! `SpoutDirectX.cpp`, github.com/leadedge/Spout2, checked 2026-11-24), so nothing is installed
//! and nothing of Spout's ships:
//! - `SpoutSenderNames`: every sender's name, 256 bytes each, sorted, ended by an empty one; as
//!   many as the registry's `MaxSenders` (64 when unset), or the size the map was made with.
//! - one map named as the sender: `SharedTextureInfo` (handle, size, DXGI format…), 280 bytes.
//! - `ActiveSenderName`: the name a receiver takes when none is picked; the newest sender's.
//! - every map has a mutex named `<map>_mutex`; the texture has `<sender>_SpoutAccessMutex`,
//!   held while it is written or read.
//!
//! A receiver drops a name whose map is gone, so a crash leaves nothing behind.
use super::FrameSink;
use crate::capture::Grab;
use std::collections::BTreeSet;
use std::ffi::{CString, c_void};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, INVALID_HANDLE_VALUE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_RESOURCE_MISC_SHARED, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIResource;
use windows::Win32::System::Memory::{
    CreateFileMappingA, FILE_MAP_ALL_ACCESS, MEMORY_BASIC_INFORMATION, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingA,
    PAGE_READWRITE, UnmapViewOfFile, VirtualQuery,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueA};
use windows::Win32::System::Threading::{CreateMutexA, ReleaseMutex, WaitForSingleObject};
use windows::core::{Interface, PCSTR};

/// Bytes a sender's name may take in Spout's maps, its ending zero included.
const NAME_ROOM: usize = 256;
/// `SharedTextureInfo`'s size.
const INFO_SIZE: usize = 280;
/// How long Spout waits for any of its mutexes, in ms: four frames at 60 fps.
const WAIT: u32 = 67;

/// One named shared memory map and its `<name>_mutex`, as `SpoutSharedMemory` makes them.
struct Shared {
    map: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    /// Bytes the view holds: the map's size, rounded up to whole pages.
    size: usize,
    mutex: HANDLE,
}

impl Shared {
    /// Opens the map, making it `size` bytes long when no app has it yet.
    fn create(name: &str, size: usize) -> Result<Shared, String> {
        let c = cstring(name);
        // SAFETY: a map backed by the paging file, its name a valid C string for the call
        let map = unsafe { CreateFileMappingA(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, size as u32, PCSTR(c.as_ptr().cast())) }
            .map_err(|e| format!("Spout's shared memory won't open: {e}"))?;
        Shared::view(map, name)
    }

    /// Opens a map some app made, or None when there is none.
    fn open(name: &str) -> Option<Shared> {
        let c = cstring(name);
        // SAFETY: as `create`
        let map = unsafe { OpenFileMappingA(FILE_MAP_ALL_ACCESS.0, false, PCSTR(c.as_ptr().cast())) }.ok()?;
        Shared::view(map, name).ok()
    }

    fn view(map: HANDLE, name: &str) -> Result<Shared, String> {
        // SAFETY: `map` is a mapping this process holds; the whole of it is viewed
        let view = unsafe { MapViewOfFile(map, FILE_MAP_ALL_ACCESS, 0, 0, 0) };
        if view.Value.is_null() {
            // SAFETY: ours, closed once
            let _ = unsafe { CloseHandle(map) };
            return Err("Spout's shared memory won't map".into());
        }
        let mut region = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: asks about the view just made
        let asked = unsafe { VirtualQuery(Some(view.Value), &mut region, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) };
        let size = if asked == 0 { 0 } else { region.RegionSize };
        // made whole first, so a failed mutex still unmaps and closes the map as it drops
        let mut shared = Shared { map, view, size, mutex: HANDLE::default() };
        shared.mutex = named_mutex(&format!("{name}_mutex")).map_err(|_| "Spout's shared memory has no lock".to_string())?;
        Ok(shared)
    }

    /// The map's bytes while its mutex is held, or None when another app held it past `WAIT`.
    fn lock(&self) -> Option<Locked<'_>> {
        held(self.mutex).then_some(Locked { shared: self })
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: each made by `create` / `open`, given back once
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            let _ = CloseHandle(self.map);
            if !self.mutex.is_invalid() {
                let _ = CloseHandle(self.mutex);
            }
        }
    }
}

/// A map's bytes with its mutex held; let go when dropped.
struct Locked<'a> {
    shared: &'a Shared,
}

impl Locked<'_> {
    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: the view is `size` bytes long and lives as long as `shared`; the mutex keeps
        // other Spout apps out while it is held
        unsafe { std::slice::from_raw_parts_mut(self.shared.view.Value.cast::<u8>(), self.shared.size) }
    }
}

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        // SAFETY: held by `lock`
        let _ = unsafe { ReleaseMutex(self.shared.mutex) };
    }
}

fn cstring(text: &str) -> CString {
    CString::new(text.replace('\0', " ")).unwrap_or_default()
}

fn named_mutex(name: &str) -> Result<HANDLE, String> {
    let c = cstring(name);
    // SAFETY: opens the named mutex, or makes it, not owned
    unsafe { CreateMutexA(None, false, PCSTR(c.as_ptr().cast())) }.map_err(|e| e.to_string())
}

/// Takes the mutex within `WAIT`. One its last holder died holding (`WAIT_ABANDONED`) is taken
/// too: it is ours then, and must be let go as any other.
fn held(mutex: HANDLE) -> bool {
    // SAFETY: a mutex handle this process holds
    let waited = unsafe { WaitForSingleObject(mutex, WAIT) };
    waited == WAIT_OBJECT_0 || waited == WAIT_ABANDONED
}

/// How many senders Spout's list holds, as every Spout app reads it from the registry.
fn most_senders() -> usize {
    let mut most: u32 = 64;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: a DWORD into a DWORD-sized buffer; on failure `most` keeps Spout's default
    let read = unsafe {
        RegGetValueA(
            HKEY_CURRENT_USER,
            PCSTR(c"Software\\Leading Edge\\Spout".as_ptr().cast()),
            PCSTR(c"MaxSenders".as_ptr().cast()),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut most as *mut u32).cast()),
            Some(&mut size),
        )
    };
    if read.is_ok() && most > 0 { most as usize } else { 64 }
}

/// The names in Spout's list: up to the first empty one, at most `most`.
fn read_names(bytes: &[u8], most: usize) -> BTreeSet<Vec<u8>> {
    bytes
        .chunks(NAME_ROOM)
        .take(most)
        .map(|slot| slot.split(|&b| b == 0).next().unwrap_or_default())
        .take_while(|name| !name.is_empty())
        .map(<[u8]>::to_vec)
        .collect()
}

/// Writes the list back, sorted (Spout keeps a `std::set`), each name zero-ended in its 256 bytes,
/// and an empty one after the last where there is room.
fn write_names(names: &BTreeSet<Vec<u8>>, bytes: &mut [u8], most: usize) {
    let mut slots = bytes.chunks_mut(NAME_ROOM).take(most);
    for name in names {
        let Some(slot) = slots.next() else { return };
        slot.fill(0);
        let length = name.len().min(slot.len() - 1);
        slot[..length].copy_from_slice(&name[..length]);
    }
    if let Some(slot) = slots.next() {
        slot.fill(0);
    }
}

/// A sender's name as Spout keeps it: no zero bytes, under 256 bytes, never empty.
fn spout_name(name: &str) -> String {
    let name = name.replace('\0', " ");
    let name = name.trim();
    let mut end = name.len().min(NAME_ROOM - 1);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    if end == 0 { "Fraktvlizer".into() } else { name[..end].into() }
}

/// What a sender writes into the map named after it (`SharedTextureInfo`).
fn info_bytes(handle: u32, (width, height): (u32, u32)) -> [u8; INFO_SIZE] {
    let mut info = [0u8; INFO_SIZE];
    let words = [handle, width, height, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32, 0];
    for (i, word) in words.iter().enumerate() {
        info[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    // the description is the host's path, which Spout's tools show; partnerId (the last 4) stays
    // 0: a GPU sender
    if let Ok(path) = std::env::current_exe() {
        let path = path.to_string_lossy();
        let length = path.len().min(255);
        info[20..20 + length].copy_from_slice(&path.as_bytes()[..length]);
    }
    info
}

/// The shared texture and its handle as Spout passes it (the legacy 32-bit one).
struct Texture {
    texture: ID3D11Texture2D,
    size: (u32, u32),
    handle: u32,
}

/// What Spout's apps see of this sender, for as long as it is listed.
struct Listed {
    /// Spout's list, held open so its name can be taken out at the end.
    names: Shared,
    info: Shared,
    access: HANDLE,
    /// Held open so the name stays for receivers that look for the active sender.
    _active: Option<Shared>,
}

/// One Spout sender, alive as long as the Send screen's thread.
pub(super) struct Spout {
    name: String,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    texture: Option<Texture>,
    listed: Option<Listed>,
    /// The info map still names a texture since replaced: set on a resize, cleared only once the
    /// write took, so a receiver holding the map's mutex at the resize never keeps a dropped handle.
    info_stale: bool,
    bgra: Vec<u8>,
}

// SAFETY: the D3D11 device and context, the handles and the maps are used by the Send screen's
// thread alone, from open to drop; none is handed elsewhere.
unsafe impl Send for Spout {}

impl Spout {
    /// A D3D11 device on the system's first adapter, as Spout's own senders use: receivers open
    /// the texture on theirs, and a legacy shared handle works only within one adapter.
    /// shortcut: on a laptop with two GPUs a receiver on the other one sees nothing; picking the
    /// adapter (by wgpu's LUID, or a setting) would fix it, when someone has one.
    pub(super) fn open(name: &str) -> Result<Spout, String> {
        let mut device = None;
        let mut context = None;
        // SAFETY: out-pointers to locals, which hold the device and context after
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .map_err(|e| format!("Spout needs Direct3D 11, which won't start here: {e}"))?;
        let (Some(device), Some(context)) = (device, context) else { return Err("Direct3D 11 gave no device".into()) };
        Ok(Spout { name: spout_name(name), device, context, texture: None, listed: None, info_stale: false, bgra: Vec::new() })
    }

    /// A shared texture of `size`, made anew when the frame's size changes.
    fn texture(&mut self, size: (u32, u32)) -> Result<bool, String> {
        if self.texture.as_ref().is_some_and(|texture| texture.size == size) {
            return Ok(false);
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size.0,
            Height: size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: D3D11_RESOURCE_MISC_SHARED.0 as u32,
        };
        let mut texture = None;
        // SAFETY: a described texture into a local
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture)) }
            .map_err(|e| format!("Direct3D 11 won't make the shared texture: {e}"))?;
        let texture = texture.ok_or("Direct3D 11 gave no texture")?;
        // SAFETY: a texture made shared above has a legacy share handle
        let handle = unsafe { texture.cast::<IDXGIResource>().and_then(|resource| resource.GetSharedHandle()) }
            .map_err(|e| format!("The shared texture has no handle: {e}"))?;
        // legacy share handles fit in 32 bits, which is how Spout's map holds them
        self.texture = Some(Texture { texture, size, handle: handle.0 as usize as u32 });
        Ok(true)
    }

    /// Puts the sender in Spout's list, its info map and access mutex beside it. A name some live
    /// sender has is refused (the next frame tries again); one left by a sender that crashed is taken.
    fn list(&self, texture: &Texture) -> Result<Listed, String> {
        let most = most_senders();
        let names = Shared::create("SpoutSenderNames", most * NAME_ROOM)?;
        let most = most.min(names.size / NAME_ROOM);
        let mut locked = names.lock().ok_or("Spout's list of senders is busy")?;
        let mut list = read_names(locked.bytes(), most);
        let name = self.name.as_bytes().to_vec();
        if list.contains(&name) {
            if Shared::open(&self.name).is_some() {
                return Err(format!("Another Spout sender is called {}: rename this screen", self.name));
            }
            list.remove(&name);
        }
        if list.len() >= most {
            return Err(format!("Spout's list holds {most} senders and is full"));
        }
        let info = Shared::create(&self.name, INFO_SIZE)?;
        {
            let mut info_locked = info.lock().ok_or("Spout's sender info is busy")?;
            let bytes = info_locked.bytes();
            if bytes.len() < INFO_SIZE {
                return Err("Spout's sender info is too small".into());
            }
            bytes[..INFO_SIZE].copy_from_slice(&info_bytes(texture.handle, texture.size));
        }
        let access = named_mutex(&format!("{}_SpoutAccessMutex", self.name))?;
        list.insert(name);
        write_names(&list, locked.bytes(), most);
        let active = set_active(&self.name);
        drop(locked);
        Ok(Listed { names, info, access, _active: active })
    }

    /// Takes the sender out of Spout's list; the newest left becomes the active one where this was.
    fn unlist(&self, listed: &Listed) {
        let most = most_senders().min(listed.names.size / NAME_ROOM);
        let Some(mut locked) = listed.names.lock() else { return };
        let mut list = read_names(locked.bytes(), most);
        if !list.remove(self.name.as_bytes()) {
            return;
        }
        write_names(&list, locked.bytes(), most);
        let active = Shared::open("ActiveSenderName").and_then(|map| {
            let mut locked = map.lock()?;
            Some(locked.bytes().split(|&b| b == 0).next().unwrap_or_default().to_vec())
        });
        // as Spout's ReleaseSenderName: the first left, where this was active or one is left
        if let Some(first) = list.first()
            && (active.as_deref() == Some(self.name.as_bytes()) || list.len() == 1)
        {
            drop(set_active(&String::from_utf8_lossy(first)));
        }
    }
}

/// Writes `name` into `ActiveSenderName`, returning the map to keep it alive.
fn set_active(name: &str) -> Option<Shared> {
    let map = Shared::create("ActiveSenderName", NAME_ROOM).ok()?;
    {
        let mut locked = map.lock()?;
        let bytes = locked.bytes();
        let length = name.len().min(NAME_ROOM - 1).min(bytes.len().saturating_sub(1));
        bytes[..length].copy_from_slice(&name.as_bytes()[..length]);
        bytes[length] = 0;
    }
    Some(map)
}

/// RGBA rows as opaque BGRA, into `into` (kept between frames, so no allocation once warm). Alpha
/// goes to full: a mask leaves it under 1, which a window never shows but a receiver may keep.
fn to_bgra(rgba: &[u8], into: &mut Vec<u8>) {
    into.clear();
    into.extend(rgba.as_chunks::<4>().0.iter().flat_map(|[r, g, b, _]| [*b, *g, *r, 255]));
}

impl FrameSink for Spout {
    fn send(&mut self, grab: &Grab) -> Result<(), String> {
        let (width, height) = grab.size;
        if grab.rgba.len() < (width * height * 4) as usize {
            return Err("a frame came short".into());
        }
        self.info_stale |= self.texture(grab.size)?;
        let texture = self.texture.as_ref().expect("made above");
        match &self.listed {
            None => {
                self.listed = Some(self.list(texture)?);
                self.info_stale = false;
            }
            // receivers see the new handle and size in the info map and open the new texture
            Some(listed) if self.info_stale => {
                let mut locked = listed.info.lock().ok_or("Spout's sender info is busy")?;
                locked.bytes()[..INFO_SIZE].copy_from_slice(&info_bytes(texture.handle, texture.size));
                self.info_stale = false;
            }
            Some(_) => {}
        }
        let listed = self.listed.as_ref().expect("listed above");
        to_bgra(&grab.rgba, &mut self.bgra);
        // a receiver copying out holds the texture: skip this frame rather than wait on
        if !held(listed.access) {
            return Ok(());
        }
        // SAFETY: `bgra` holds the whole frame in rows `width * 4` long, copied before the call
        // returns; Flush hands the copy to the GPU before receivers are let in again
        unsafe {
            self.context.UpdateSubresource(&texture.texture, 0, None, self.bgra.as_ptr().cast::<c_void>(), width * 4, 0);
            self.context.Flush();
            let _ = ReleaseMutex(listed.access);
        }
        Ok(())
    }
}

impl Drop for Spout {
    fn drop(&mut self) {
        if let Some(listed) = self.listed.take() {
            self.unlist(&listed);
            // SAFETY: made by `list`, closed once; the maps close as `Listed` drops
            let _ = unsafe { CloseHandle(listed.access) };
        }
    }
}

#[cfg(test)]
mod tests;
