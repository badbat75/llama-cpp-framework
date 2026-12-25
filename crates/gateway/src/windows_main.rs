//! `pai-gateway service` under the Windows service dispatcher (GW8c).

use std::ffi::OsString;
use std::sync::Arc;
use std::time::Duration;

use pai_gateway::service::{await_addresses, FileSink};
use windows_service::service::{
    ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{
    self, ServiceControlHandlerResult, ServiceStatusHandle,
};
use windows_service::{define_windows_service, service_dispatcher};

/// The service's name, as the MSI installs it.
const SERVICE: &str = "private-ai-gateway";

define_windows_service!(ffi_service_main, service_main);

/// Hands the process to the SCM's dispatcher until the service stopped; the
/// process's exit code, which is 1 from a console.
pub fn run() -> i32 {
    match service_dispatcher::start(SERVICE, ffi_service_main) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{}", pai_core::strings::fill("error-line", &[&e]));
            1
        }
    }
}

fn service_main(_arguments: Vec<OsString>) {
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let mut tx = Some(tx);
    let registered = service_control_handler::register(SERVICE, move |control| match control {
        ServiceControl::Stop => {
            if let Some(tx) = tx.take() {
                let _ = tx.send(());
            }
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    });
    let Ok(status) = registered else {
        return;
    };
    set(
        &status,
        ServiceState::StartPending,
        ServiceExitCode::NO_ERROR,
    );
    await_addresses(&crate::config_path());
    set(&status, ServiceState::Running, ServiceExitCode::NO_ERROR);
    let log = Arc::new(FileSink::new(pai_core::paths::gateway_log()));
    let stop = async {
        let _ = rx.await;
    };
    // A failure of its own is a code the SCM does not retry: `failed`.
    let exit = match crate::serve(log, stop) {
        0 => ServiceExitCode::NO_ERROR,
        code => ServiceExitCode::ServiceSpecific(code.unsigned_abs()),
    };
    set(&status, ServiceState::Stopped, exit);
}

/// Reports `state` to the SCM; only a running service takes a stop.
fn set(status: &ServiceStatusHandle, state: ServiceState, exit_code: ServiceExitCode) {
    let running = state == ServiceState::Running;
    let pending = state == ServiceState::StartPending;
    let _ = status.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted: if running {
            ServiceControlAccept::STOP
        } else {
            ServiceControlAccept::empty()
        },
        exit_code,
        checkpoint: 0,
        // The wait for an address, with a margin.
        wait_hint: Duration::from_secs(if pending { 90 } else { 0 }),
        process_id: None,
    });
}
