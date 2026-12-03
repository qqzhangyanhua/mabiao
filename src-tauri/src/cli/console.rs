//! 发布包在 Windows 上是图形子系统，从终端启动时没有控制台。
//! 子命令写出之前挂上父进程的控制台；挂不上才新开一个。
//! 无参数启动图形界面时不调用这里。

#[cfg(windows)]
pub(super) fn attach_for_cli() {
    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_SHARE_WRITE: u32 = 2;
    const OPEN_EXISTING: u32 = 3;

    #[link(name = "kernel32")]
    extern "system" {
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

    unsafe {
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 && AllocConsole() == 0 {
            return;
        }
        bind_console_output(STD_OUTPUT_HANDLE);
        bind_console_output(STD_ERROR_HANDLE);
    }

    unsafe fn bind_console_output(std_handle: u32) {
        use std::fs::File;
        use std::os::windows::io::FromRawHandle;

        let name: Vec<u16> = "CONOUT$\0".encode_utf16().collect();
        let handle = CreateFileW(
            name.as_ptr(),
            GENERIC_WRITE,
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
        // 标准输出是第一次写入时才取的。句柄留着，Rust 才会拿到这块控制台。
        std::mem::forget(File::from_raw_handle(handle));
    }
}

#[cfg(not(windows))]
pub(super) fn attach_for_cli() {}
