//! 发布包在 Windows 上是图形子系统，从终端启动时没有控制台。
//! 子命令写出之前挂上父进程的控制台；挂不上才新开一个。
//! 无参数启动图形界面时不调用这里。

#[cfg(windows)]
pub(super) fn attach_for_cli() {
    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
    const STD_INPUT_HANDLE: u32 = -10i32 as u32;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_TYPE_UNKNOWN: u32 = 0;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(std_handle: u32) -> *mut core::ffi::c_void;
        fn GetFileType(file: *mut core::ffi::c_void) -> u32;
        fn AttachConsole(process_id: u32) -> i32;
        fn AllocConsole() -> i32;
        fn SetStdHandle(std_handle: u32, handle: *mut core::ffi::c_void) -> i32;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *mut core::ffi::c_void,
            disposition: u32,
            flags: u32,
            template: *mut core::ffi::c_void,
        ) -> *mut core::ffi::c_void;
    }

    unsafe fn stdout_is_open() -> bool {
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        if handle.is_null() || handle == -1isize as *mut core::ffi::c_void {
            return false;
        }
        GetFileType(handle) != FILE_TYPE_UNKNOWN
    }

    unsafe {
        // 调用方已经接了管道时，不要换成控制台，否则输出进不了管道，退出码仍是 0。
        if stdout_is_open() {
            return;
        }
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 && AllocConsole() == 0 {
            return;
        }
        bind_console(STD_INPUT_HANDLE, "CONIN$\0", GENERIC_READ);
        bind_console(STD_OUTPUT_HANDLE, "CONOUT$\0", GENERIC_WRITE);
        bind_console(STD_ERROR_HANDLE, "CONOUT$\0", GENERIC_WRITE);
    }

    unsafe fn bind_console(std_handle: u32, device: &str, access: u32) {
        use std::fs::File;
        use std::os::windows::io::FromRawHandle;

        const FILE_SHARE_READ: u32 = 1;
        const FILE_SHARE_WRITE: u32 = 2;
        const OPEN_EXISTING: u32 = 3;
        let name: Vec<u16> = device.encode_utf16().collect();
        let handle = CreateFileW(
            name.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if handle.is_null() || handle == -1isize as *mut core::ffi::c_void {
            return;
        }
        if SetStdHandle(std_handle, handle) == 0 {
            drop(File::from_raw_handle(handle));
            return;
        }
        // 标准流是第一次使用时才取的。句柄留着，Rust 才会拿到这块控制台。
        std::mem::forget(File::from_raw_handle(handle));
    }
}

#[cfg(not(windows))]
pub(super) fn attach_for_cli() {}
