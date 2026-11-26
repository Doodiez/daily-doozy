//! Windows-specific helpers: desktop attachment (Rainmeter style), running programs,
//! single-instance lock.

use serde::Serialize;
use windows::core::{w, PWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_HWNDPARENT,
    HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOWNOACTIVATE,
};

/* ---------- desktop attachment ----------
   The widget is *owned* by the desktop window (Progman), so "Show desktop" / Win+D
   doesn't minimize it, and it is kept underneath normal app windows. */

pub fn send_to_back(hwnd: HWND) {
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
    }
}

pub fn attach_to_desktop(hwnd: HWND) {
    unsafe {
        if let Ok(progman) = FindWindowW(w!("Progman"), None) {
            SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, progman.0 as isize);
        }
    }
    send_to_back(hwnd);
}

pub fn detach_from_desktop(hwnd: HWND) {
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, 0);
    }
}

/// Safety net: if something minimized the widget anyway, put it straight back.
pub fn restore_if_minimized(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            send_to_back(hwnd);
        }
    }
}

/* ---------- running programs ---------- */

#[derive(Serialize, Clone, PartialEq)]
pub struct Proc {
    pub name: String,
    /// Full exe path; empty when Windows hides it (e.g. games running as admin).
    pub path: String,
}

fn wide_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn path_of(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = [0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut size).is_ok();
        let _ = CloseHandle(h);
        if ok { String::from_utf16_lossy(&buf[..size as usize]) } else { String::new() }
    }
}

/// One entry per distinct (exe name, path).
pub fn list_processes() -> Vec<Proc> {
    let mut out: Vec<Proc> = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut pe = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut pe).is_ok();
        while ok {
            let name = wide_to_string(&pe.szExeFile);
            if !name.is_empty() {
                let path = if pe.th32ProcessID > 4 { path_of(pe.th32ProcessID) } else { String::new() };
                let p = Proc { name, path };
                if !out.contains(&p) {
                    out.push(p);
                }
            }
            ok = Process32NextW(snap, &mut pe).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

/* ---------- single instance ---------- */

/// Returns false if another copy of the widget is already running.
pub fn claim_single_instance() -> bool {
    unsafe {
        let handle = CreateMutexW(None, false, w!("Local\\DailyDoozyWidget"));
        let already = GetLastError() == ERROR_ALREADY_EXISTS;
        // keep the mutex for the life of the process
        std::mem::forget(handle);
        !already
    }
}
