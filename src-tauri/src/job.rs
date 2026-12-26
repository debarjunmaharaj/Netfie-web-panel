//! Windows Job Object wrapper ensuring all spawned child processes terminate
//! automatically if Netfie Web Panel exits or crashes (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`).

#[cfg(windows)]
pub struct JobObject {
    handle: isize,
}

#[cfg(not(windows))]
pub struct JobObject;

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::mem::size_of;

    pub const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
    pub const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: i32 = 9;
    pub const PROCESS_SET_QUOTA: u32 = 0x0100;
    pub const PROCESS_TERMINATE: u32 = 0x0001;

    #[repr(C)]
    #[derive(Default, Copy, Clone)]
    pub struct IoCounters {
        pub read_operation_count: u64,
        pub write_operation_count: u64,
        pub other_operation_count: u64,
        pub read_transfer_count: u64,
        pub write_transfer_count: u64,
        pub other_transfer_count: u64,
    }

    #[repr(C)]
    #[derive(Default, Copy, Clone)]
    pub struct JobObjectBasicLimitInformation {
        pub per_process_user_time_limit: i64,
        pub per_job_user_time_limit: i64,
        pub limit_flags: u32,
        pub minimum_working_set_size: usize,
        pub maximum_working_set_size: usize,
        pub active_process_limit: u32,
        pub affinity: usize,
        pub priority_class: u32,
        pub scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default, Copy, Clone)]
    pub struct JobObjectExtendedLimitInformation {
        pub basic_limit_information: JobObjectBasicLimitInformation,
        pub io_info: IoCounters,
        pub process_memory_limit: usize,
        pub job_memory_limit: usize,
        pub peak_process_memory_used: usize,
        pub peak_job_memory_used: usize,
    }

    extern "system" {
        pub fn CreateJobObjectW(security_attributes: *mut c_void, name: *const u16) -> isize;
        pub fn SetInformationJobObject(
            job: isize,
            info_class: i32,
            info: *const c_void,
            info_length: u32,
        ) -> i32;
        pub fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> isize;
        pub fn AssignProcessToJobObject(job: isize, process: isize) -> i32;
        pub fn CloseHandle(handle: isize) -> i32;
    }

    pub fn create_kill_on_close_job() -> Option<isize> {
        unsafe {
            let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
            if job == 0 {
                return None;
            }
            let mut info = JobObjectExtendedLimitInformation::default();
            info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                &info as *const _ as *const c_void,
                size_of::<JobObjectExtendedLimitInformation>() as u32,
            );
            if ok == 0 {
                CloseHandle(job);
                return None;
            }
            Some(job)
        }
    }

    pub fn assign_pid(job: isize, pid: u32) -> bool {
        unsafe {
            let proc_handle = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            if proc_handle == 0 {
                return false;
            }
            let ok = AssignProcessToJobObject(job, proc_handle) != 0;
            CloseHandle(proc_handle);
            ok
        }
    }

    pub fn close(job: isize) {
        unsafe {
            CloseHandle(job);
        }
    }
}

#[cfg(windows)]
impl JobObject {
    pub fn new() -> Option<Self> {
        win::create_kill_on_close_job().map(|handle| Self { handle })
    }

    pub fn assign_pid(&self, pid: u32) -> bool {
        win::assign_pid(self.handle, pid)
    }
}

#[cfg(windows)]
impl Drop for JobObject {
    fn drop(&mut self) {
        win::close(self.handle);
    }
}

#[cfg(not(windows))]
impl JobObject {
    pub fn new() -> Option<Self> {
        Some(Self)
    }
    pub fn assign_pid(&self, _pid: u32) -> bool {
        true
    }
}
