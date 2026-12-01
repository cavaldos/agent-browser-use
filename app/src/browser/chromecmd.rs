//! Own the local browser and its Unix process group, not other Chrome instances.

use tokio::process::{Child, Command};

pub struct BrowserProcess {
    pub child: Child,
    #[cfg(unix)]
    group: Option<nix::unistd::Pid>,
}

impl BrowserProcess {
    pub fn spawn(cmd: &mut Command) -> std::io::Result<Self> {
        cmd.kill_on_drop(true);
        #[cfg(unix)]
        cmd.process_group(0);
        #[cfg(target_os = "linux")]
        parent_death_signal(cmd);
        let child = cmd.spawn()?;
        Ok(Self {
            #[cfg(unix)]
            group: child.id().map(|pid| nix::unistd::Pid::from_raw(pid as i32)),
            child,
        })
    }

    pub async fn kill(&mut self) {
        #[cfg(unix)]
        self.kill_group();
        let _ = self.child.kill().await;
    }

    #[cfg(unix)]
    fn kill_group(&mut self) {
        use nix::sys::signal::{killpg, Signal};
        if let Some(group) = self.group.take() {
            let _ = killpg(group, Signal::SIGKILL);
        }
    }
}

#[cfg(unix)]
impl Drop for BrowserProcess {
    fn drop(&mut self) {
        // Reaping the browser leader (or cancelling launch) can leave descendants behind.
        self.kill_group();
    }
}

// Linux's parent-death signal protects the browser leader, not its descendants.
#[cfg(target_os = "linux")]
fn parent_death_signal(cmd: &mut Command) {
    if std::env::var_os("LAMBDA_TASK_ROOT").is_some() {
        return;
    }
    // SAFETY: prctl(2) is async-signal-safe and allocates nothing.
    unsafe {
        cmd.pre_exec(|| {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL as libc::c_ulong) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}
