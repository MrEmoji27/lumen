//! What a native crash or a frozen window leaves in crash.log: the exception, and the modules on the stack.

use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};

use windows::Win32::Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE, HMODULE};
use windows::Win32::System::Diagnostics::Debug::{
    CONTEXT, CONTEXT_CONTROL_AMD64, EXCEPTION_POINTERS, GetThreadContext, RtlLookupFunctionEntry, RtlVirtualUnwind,
    SetUnhandledExceptionFilter, UNW_FLAG_NHANDLER,
};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW, GetModuleHandleExW,
};
use windows::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentThread, ResumeThread, SuspendThread};
use windows::core::PCWSTR;

const FRAMES: usize = 24;
const SCAN_WORDS: usize = 4096;

// windows-rs declares the x64 CONTEXT 8-aligned; Windows writes it with aligned SSE stores.
#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct Ctx(CONTEXT);

impl Ctx {
    fn control() -> Ctx {
        Ctx(CONTEXT { ContextFlags: CONTEXT_CONTROL_AMD64, ..Default::default() })
    }
}

static NOTE: OnceLock<fn(&str)> = OnceLock::new();
static UI_THREAD: OnceLock<isize> = OnceLock::new();

/// On the UI thread, once: `note` gets one line per crash.
pub fn install(note: fn(&str)) {
    let _ = NOTE.set(note);
    unsafe {
        SetUnhandledExceptionFilter(Some(on_crash));
        let me = GetCurrentProcess();
        let mut h = HANDLE::default();
        if DuplicateHandle(me, GetCurrentThread(), me, &mut h, 0, false, DUPLICATE_SAME_ACCESS).is_ok() {
            let _ = UI_THREAD.set(h.0 as isize);
        }
    }
}

// Runs on the crashing thread. Windows still reports the crash after it (continue search).
unsafe extern "system" fn on_crash(info: *const EXCEPTION_POINTERS) -> i32 {
    static ONCE: AtomicBool = AtomicBool::new(false);
    if ONCE.swap(true, Ordering::SeqCst) {
        return 0;
    }
    let Some(p) = (unsafe { info.as_ref() }) else { return 0 };
    let Some(rec) = (unsafe { p.ExceptionRecord.as_ref() }) else { return 0 };
    let mut line = format!("native crash: code 0x{:08X} at {}", rec.ExceptionCode.0 as u32, place(rec.ExceptionAddress as usize));
    let n = (rec.NumberParameters as usize).min(4);
    if n > 0 {
        line.push_str(" args");
        for a in &rec.ExceptionInformation[..n] {
            line.push_str(&format!(" 0x{a:X}"));
        }
    }
    if let Some(ctx) = unsafe { p.ContextRecord.as_ref() } {
        line.push_str("; stack ");
        line.push_str(&walk(Ctx(*ctx)).join(" < "));
    }
    if let Some(note) = NOTE.get() {
        note(&line);
    }
    0
}

fn walk(mut c: Ctx) -> Vec<String> {
    let ctx = &mut c.0;
    let mut out: Vec<String> = Vec::new();
    for _ in 0..FRAMES {
        let pc = ctx.Rip;
        if pc == 0 || module_of(pc as usize).is_none() {
            break;
        }
        let at = place(pc as usize);
        if out.last() != Some(&at) {
            out.push(at);
        }
        let mut base = 0u64;
        let f = unsafe { RtlLookupFunctionEntry(pc, &mut base, None) };
        if f.is_null() {
            // A leaf function: its return address is on top of the stack.
            if readable(ctx.Rsp as usize, 8) == 0 {
                break;
            }
            ctx.Rip = unsafe { *(ctx.Rsp as *const u64) };
            ctx.Rsp += 8;
        } else {
            let mut data = std::ptr::null_mut();
            let mut frame = 0u64;
            unsafe { RtlVirtualUnwind(UNW_FLAG_NHANDLER, base, pc, f, ctx, &mut data, &mut frame, None) };
        }
    }
    out
}

/// The UI thread's place and the code addresses on its stack, for a freeze. The thread is stopped
/// only to copy its registers and raw stack: nothing that could take a lock runs while it is.
pub fn ui_stack() -> String {
    let Some(&h) = UI_THREAD.get() else { return String::new() };
    let h = HANDLE(h as _);
    let mut copy = vec![0u64; SCAN_WORDS];
    let mut c = Ctx::control();
    let ctx = &mut c.0;
    let mut words = 0;
    unsafe {
        if SuspendThread(h) == u32::MAX {
            return String::new();
        }
        if GetThreadContext(h, ctx).is_ok() && ctx.Rsp != 0 {
            words = (readable(ctx.Rsp as usize, SCAN_WORDS * 8) / 8).min(SCAN_WORDS);
            std::ptr::copy_nonoverlapping(ctx.Rsp as *const u64, copy.as_mut_ptr(), words);
        }
        ResumeThread(h);
    }
    if ctx.Rip == 0 {
        return String::new();
    }
    // Not an unwind: every word on the stack that points into a loaded module, nearest first.
    let mut out = vec![place(ctx.Rip as usize)];
    for &w in &copy[..words] {
        if out.len() >= FRAMES {
            break;
        }
        if w > 0x10000 && module_of(w as usize).is_some() {
            let at = place(w as usize);
            if !out.contains(&at) {
                out.push(at);
            }
        }
    }
    format!("ui thread at {}", out.join(" < "))
}

// How many bytes from `at` (up to `want`) are committed and readable in one region.
fn readable(at: usize, want: usize) -> usize {
    use windows::Win32::System::Memory::{MEM_COMMIT, PAGE_GUARD, PAGE_NOACCESS};
    let mut mbi = MEMORY_BASIC_INFORMATION::default();
    if at == 0 || unsafe { VirtualQuery(Some(at as *const _), &mut mbi, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
        return 0;
    }
    if mbi.State != MEM_COMMIT || (mbi.Protect.0 & (PAGE_NOACCESS.0 | PAGE_GUARD.0)) != 0 || mbi.Protect.0 == 0 {
        return 0;
    }
    (mbi.BaseAddress as usize + mbi.RegionSize).saturating_sub(at).min(want)
}

fn module_of(addr: usize) -> Option<HMODULE> {
    let mut m = HMODULE::default();
    let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    unsafe { GetModuleHandleExW(flags, PCWSTR(addr as *const u16), &mut m) }.ok()?;
    Some(m)
}

fn place(addr: usize) -> String {
    let Some(m) = module_of(addr) else { return format!("0x{addr:X}") };
    let mut buf = [0u16; 260];
    let n = unsafe { GetModuleFileNameW(Some(m), &mut buf) } as usize;
    let path = String::from_utf16_lossy(&buf[..n]);
    let name = path.rsplit('\\').next().unwrap_or("?");
    format!("{name}+0x{:X}", addr - m.0 as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_names_the_module_not_the_path() {
        let here = place(a_place_names_the_module_not_the_path as fn() as usize);
        assert!(here.contains(".exe+0x"), "{here}");
        assert!(!here.contains('\\'), "{here}");
        assert!(place(0x10).starts_with("0x"));
    }

    #[test]
    fn the_walk_starts_where_the_thread_is() {
        let mut c = Ctx::control();
        unsafe { windows::Win32::System::Diagnostics::Debug::RtlCaptureContext(&mut c.0) };
        let frames = walk(c);
        assert!(frames.len() > 2, "{frames:?}");
        assert!(frames.iter().all(|f| !f.contains('\\')));
    }
}
