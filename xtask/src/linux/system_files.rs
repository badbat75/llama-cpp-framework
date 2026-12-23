//! The system files the `-core` package ships so the manager runs as a
//! service: its systemd unit, the D-Bus policy of its bus name, the polkit
//! actions it checks and the rules deciding `configure`, the sysusers.d
//! entry of the service user and the administrators' group, the observer's
//! socket and service units and its sysusers.d entry, the PAM service
//! of the web sign-in (a conffile, one text per format), and the
//! maintainer scripts that create the user and enable, start and stop the
//! manager; the instance unit, the `llama.cpp.target` every instance is
//! ordered before with its `multi-user.target.wants/` link, and the
//! maintainer scripts that stop the running instances and start them
//! again, which the engine's package ships; and the unit of the web
//! service, the sysusers.d entry of its user and its maintainer scripts,
//! which the `-bff` package ships; and the unit, the sysusers.d entry and the
//! bootstrap file `gateway.ini` of pai-gateway, which the `-gateway` package
//! ships (shipped disabled). The engine's
//! package also ships its defaults read-only, which its maintainer scripts
//! copy into the engine's configuration directory when missing.

use crate::common::components::Component;
use crate::common::configurator::set_mode;
use crate::common::INSTALL_LISTEN;
use anyhow::{Context, Result};
use std::path::Path;

/// Where the package places pai-manager (`package::place`), which the units
/// call by full path.
const MANAGER_EXE: &str = "/usr/libexec/private-ai/pai-manager";
/// The manager's bus name (`dbus::BUS_NAME` in the manager).
const BUS_NAME: &str = "org.privateai.Manager1";
/// The manager's unit.
const MANAGER_SERVICE: &str = "private-ai-manager.service";
/// Where the package places pai-bff (`package::place`).
const BFF_EXE: &str = "/usr/libexec/private-ai/pai-bff";
/// The web service's unit.
const BFF_SERVICE: &str = "private-ai-bff.service";
/// Where the package places pai-gateway (`package::place`).
const GATEWAY_EXE: &str = "/usr/libexec/private-ai/pai-gateway";
/// The gateway's unit.
const GATEWAY_SERVICE: &str = "private-ai-gateway.service";
/// The observer's socket unit, enabled and started with the core.
const OBSERVER_SOCKET: &str = "private-ai-observer.socket";
/// The observer's service unit, enabled and started beside the manager's.
const OBSERVER_SERVICE: &str = "private-ai-observer.service";
/// The gateway's bootstrap file, relative to the package root: a conffile,
/// kept on upgrade (`Listen` and `Source`, ARCHITECTURE.md "The gateway (R11").
pub const GATEWAY_CONFIG: &str = "etc/private-ai/gateway.ini";
/// Every instance's unit, for systemctl.
const INSTANCES: &str = "'llama.cpp@*.service'";
/// Where the engine's scripts record the instances running before its files
/// are replaced, one unit per line, for the scripts that run after. Under
/// /run, emptied at boot, when the enabled instances start on their own.
const RECORD: &str = "/run/llama.cpp.instances";
/// The engine's configuration directory, where the manager keeps the
/// instance files (`paths::engine_config_dir` in pai-core).
const ENGINE_ETC: &str = "/etc/llama.cpp";
/// The links `systemctl enable` makes for an enabled instance (the
/// template's `WantedBy=multi-user.target`), up to the instance's id.
const INSTANCE_LINKS: &str = "/etc/systemd/system/multi-user.target.wants/llama.cpp@";
/// The engine's tmpfiles.d entry, by name.
const TMPFILES_NAME: &str = "llama.cpp.conf";
/// The core's tmpfiles.d entry, by name.
const CORE_TMPFILES_NAME: &str = "private-ai.conf";
/// The target every instance is ordered before, the one name another unit
/// gives its `After=` (which takes no globs).
const TARGET_UNIT: &str = "usr/lib/systemd/system/llama.cpp.target";
/// The link that pulls the target into the boot transaction, under the
/// package's own `multi-user.target.wants/` (the way systemd's own static
/// units are pulled in: no enable step, no state).
pub const TARGET_LINK: &str = "usr/lib/systemd/system/multi-user.target.wants/llama.cpp.target";
/// Where the engine's package ships its defaults, read-only.
const ENGINE_DEFAULTS: &str = "/usr/share/private-ai/llama.cpp";
/// The group of the administrators, who may change the configuration
/// (`PAI_GROUP` in the manager).
const ADMIN_GROUP: &str = "pai";
/// The group of the unattended clients, who hold `control` and `tune` with
/// no password from any session (ARCHITECTURE.md "Unattended clients").
const AUTOMATION_GROUP: &str = "pai-automation";
/// Asks the system bus to read its policies again.
const RELOAD_BUS: &str =
    "busctl call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig";

/// The header of every generated file of the core package, behind the
/// comment marker `mark`.
fn header(mark: &str) -> String {
    header_of(Component::Core, mark)
}

/// The header of a generated file of package `c`.
fn header_of(c: Component, mark: &str) -> String {
    format!(
        "{mark} Installed by the {} package, generated by its package phase\n\
         {mark} (xtask/src/linux/system_files.rs). Overwritten on every upgrade.\n",
        c.package()
    )
}

/// The system files, by path under the package root, with their text.
pub fn files() -> Vec<(&'static str, String)> {
    vec![
        (
            "usr/lib/systemd/system/private-ai-manager.service",
            manager_unit(),
        ),
        ("usr/lib/systemd/system/llama.cpp@.service", instance_unit()),
        (TARGET_UNIT, llama_cpp_target()),
        (
            "usr/share/dbus-1/system.d/org.privateai.Manager1.conf",
            dbus_policy(),
        ),
        (
            "usr/share/polkit-1/actions/org.privateai.manager.policy",
            polkit_policy(),
        ),
        (
            "usr/share/polkit-1/rules.d/50-private-ai.rules",
            polkit_rules(),
        ),
        ("usr/lib/sysusers.d/private-ai.conf", sysusers()),
        ("usr/lib/systemd/system/private-ai-bff.service", bff_unit()),
        ("usr/lib/sysusers.d/private-ai-bff.conf", bff_sysusers()),
        (
            "usr/lib/systemd/system/private-ai-gateway.service",
            gateway_unit(),
        ),
        (
            "usr/lib/sysusers.d/private-ai-gateway.conf",
            gateway_sysusers(),
        ),
        (GATEWAY_CONFIG, gateway_config()),
        (
            "usr/lib/systemd/system/private-ai-observer.socket",
            observer_socket(),
        ),
        (
            "usr/lib/systemd/system/private-ai-observer.service",
            observer_unit(),
        ),
        (
            "usr/lib/sysusers.d/private-ai-observer.conf",
            observer_sysusers(),
        ),
        (
            "usr/share/private-ai/llama.cpp/server@default.ini",
            include_str!("../../../crates/core/defaults/server@default.ini").to_string(),
        ),
        (
            "usr/share/private-ai/llama.cpp/models.ini",
            include_str!("../../../crates/core/defaults/models.ini").to_string(),
        ),
        (
            "usr/share/private-ai/llama.cpp/instance-profiles.ini",
            include_str!("../../../crates/core/defaults/instance-profiles.ini").to_string(),
        ),
        (
            "usr/share/private-ai/llama.cpp/instances.ini",
            include_str!("../../../crates/core/defaults/instances.ini").to_string(),
        ),
        ("usr/lib/tmpfiles.d/llama.cpp.conf", engine_tmpfiles()),
        ("usr/lib/tmpfiles.d/private-ai.conf", core_tmpfiles()),
    ]
}

/// The core's tmpfiles.d entry: the service user's home, 0751 so the other
/// users may reach a known path without listing it, and the models folder
/// the instances and `pai` share, 2775 under the group `pai`, with a default
/// ACL giving the group write to what either account creates in it. The
/// `:` makes the home's mode apply only when the folder is created: an
/// existing home keeps its mode, and the packages' `chmod o+x` adds the
/// traverse bit to it (ARCHITECTURE.md "The home's mode").
fn core_tmpfiles() -> String {
    format!(
        "{}d /var/lib/private-ai :0751 private-ai private-ai -\n\
         d /var/lib/private-ai/models 2775 private-ai pai -\n\
         a+ /var/lib/private-ai/models - - - - d:group:pai:rwx\n",
        header("#")
    )
}

/// The engine's tmpfiles.d entry: the instances' shared default models
/// folder (`paths::instance_models_dir`), readable by everyone, written by
/// the service user. Not a StateDirectory= of the instance unit, which
/// creates only the data root under the home.
fn engine_tmpfiles() -> String {
    format!(
        "{}d /var/lib/llama.cpp 0755 root root -\n\
         d /var/lib/llama.cpp/models 0755 private-ai private-ai -\n",
        header_of(Component::Llama, "#")
    )
}

/// Applies the tmpfiles.d entry `name` from a `.deb` postinst, as
/// debhelper's autoscript postinst-init-tmpfiles does, behind `indent`.
fn deb_create_tmpfiles(name: &str, indent: &str) -> String {
    format!(
        "{indent}if [ -x \"$(command -v systemd-tmpfiles)\" ]; then\n\
         {indent}\tsystemd-tmpfiles ${{DPKG_ROOT:+--root=\"$DPKG_ROOT\"}} --create {name} || true\n\
         {indent}fi\n"
    )
}

/// `private-ai-manager.service`: `pai-manager serve`, as root.
pub fn manager_unit() -> String {
    format!(
        "{}# Local changes go in a drop-in: systemctl edit {MANAGER_SERVICE}\n\
         \n\
         [Unit]\n\
         Description=Private AI Framework manager\n\
         \n\
         [Service]\n\
         Type=dbus\n\
         BusName={BUS_NAME}\n\
         ExecStart={MANAGER_EXE} serve\n\
         # The services' home: a blank ModelsDir means the same to the manager as to the instances.\n\
         Environment=HOME=/var/lib/private-ai\n\
         # The framework's (bff.ini) and the engine's (the instance files).\n\
         ConfigurationDirectory=private-ai llama.cpp\n\
         ConfigurationDirectoryMode=0755\n\
         Restart=on-failure\n\
         \n\
         [Install]\n\
         WantedBy=multi-user.target\n",
        header("#")
    )
}

/// `llama.cpp@.service`: `pai-manager run-instance %i`, as the service user.
pub fn instance_unit() -> String {
    format!(
        "{}# Started and stopped through the manager; at boot once enabled\n\
         # (systemctl enable llama.cpp@<id>, the configurator's start at boot).\n\
         \n\
         [Unit]\n\
         Description=llama.cpp server %i (Private AI Framework)\n\
         After=network-online.target\n\
         Wants=network-online.target\n\
         # Ordering only, no requirement: the manager renders each instance's\n\
         # models@<id>.ini at its own start, so an enabled instance that starts\n\
         # at boot starts once that render stands.\n\
         After=private-ai-manager.service\n\
         # The launcher is the framework's, which this package does not require.\n\
         ConditionFileIsExecutable={MANAGER_EXE}\n\
         # The one name another unit orders itself after (`After=` takes no\n\
         # globs): ordering only, the target pulls nothing in.\n\
         Before=llama.cpp.target\n\
         \n\
         [Service]\n\
         Type=exec\n\
         User=private-ai\n\
         Group=private-ai\n\
         SupplementaryGroups=render video\n\
         # The launcher's data root; the home is the core's tmpfiles.d line.\n\
         StateDirectory=private-ai/.local/share/private-ai\n\
         StateDirectoryMode=0750\n\
         # systemd-oomd picks an engine last: an instance holds the GPU memory the node is for.\n\
         ManagedOOMPreference=avoid\n\
         ExecStart={MANAGER_EXE} run-instance %i\n\
         # The start job ends once the router answers: systemd counts the start\n\
         # done when this command exits and takes it into account for the\n\
         # Before=/After= ordering (systemd.service(5)), so a unit ordered after\n\
         # this instance starts once the server listens. No `-` prefix: a manager\n\
         # with no `wait-ready` answers a non-zero code, and the engine's package\n\
         # keeps that pair honest (its Breaks and Conflicts on an older core,\n\
         # `linux::package`).\n\
         ExecStartPost={MANAGER_EXE} wait-ready %i\n\
         # The backstop behind the command's own deadline: a systemd start\n\
         # timeout is abnormal, and Restart=on-abnormal would restart a load\n\
         # that is only slow, so the command's deadline must come first.\n\
         TimeoutStartSec=11min\n\
         # The stop first saves the conversation snapshots; this bounds that save.\n\
         # save-slots holds 240 s (SAVE_BUDGET), so 250 keeps the save 10 s of\n\
         # margin in the ExecStop window; after SIGTERM the wait is bounded by\n\
         # the same 250 s, when systemd's SIGKILL comes.\n\
         ExecStop={MANAGER_EXE} save-slots %i\n\
         TimeoutStopSec=250\n\
         # That kill counts clean (systemd.service(5), SuccessExitStatus=), so\n\
         # a stop that ends in SIGKILL marks no failure and Restart=on-abnormal\n\
         # restarts no instance.\n\
         SuccessExitStatus=SIGKILL\n\
         Restart=on-abnormal\n\
         RestartSec=5\n\
         \n\
         [Install]\n\
         WantedBy=multi-user.target\n",
        header_of(Component::Llama, "#")
    )
}

/// `llama.cpp.target`: the one name every instance is ordered before, so
/// another unit has one name to order itself after (`After=` takes no globs).
/// Static: no `[Install]`, it is pulled into the boot transaction by the link
/// the package ships ([`TARGET_LINK`], the way systemd's own static units
/// are), and no `PartOf=`: stopping the target must not stop the instances,
/// which the manager starts and stops one by one.
fn llama_cpp_target() -> String {
    format!(
        "{}# Ordered before by every instance (llama.cpp@.service, Before=).\n\
         # Reached at boot once every enabled instance's start has ended, the\n\
         # ExecStartPost= included. Nothing enables it and it starts nothing.\n\
         \n\
         [Unit]\n\
         Description=llama.cpp servers (Private AI Framework)\n",
        header_of(Component::Llama, "#")
    )
}

/// `private-ai-bff.service`: pai-bff, the web service.
/// Its static system user, which reads `/etc/private-ai/bff.ini` and writes
/// nothing; hardened (systemd.exec(5)). Wants the manager and the observer
/// and starts after both (ARCHITECTURE.md, "Always running, and the node's
/// metrics").
pub fn bff_unit() -> String {
    format!(
        "{}# Local changes go in a drop-in: systemctl edit {BFF_SERVICE}\n\
         \n\
         [Unit]\n\
         Description=Private AI Framework web service\n\
         # Wants=, not Requires=: a missing or stopped manager or observer ends\n\
         # no session, the routes that need one answer their 503; After= gives\n\
         # the boot order and, reversed, the stop order (systemd.unit(5)).\n\
         Wants={MANAGER_SERVICE} {OBSERVER_SERVICE}\n\
         After={MANAGER_SERVICE} {OBSERVER_SOCKET}\n\
         \n\
         [Service]\n\
         Type=exec\n\
         ExecStart={BFF_EXE}\n\
         # A static user: dbus-daemon drops a DynamicUser= at Hello, and the bff calls\n\
         # the manager on the system bus (sources: the unit's test in system_files.rs).\n\
         User=private-ai-bff\n\
         Group=private-ai-bff\n\
         ProtectSystem=strict\n\
         ProtectHome=yes\n\
         PrivateTmp=yes\n\
         RemoveIPC=yes\n\
         NoNewPrivileges=yes\n\
         RestrictSUIDSGID=yes\n\
         CapabilityBoundingSet=\n\
         PrivateDevices=yes\n\
         ProtectKernelTunables=yes\n\
         ProtectKernelModules=yes\n\
         ProtectControlGroups=yes\n\
         # glibc's getifaddrs, which the bind choice reads, needs AF_NETLINK\n\
         # (ARCHITECTURE.md, the bind section's \"Linux units\").\n\
         RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6 AF_NETLINK\n\
         Restart=on-failure\n\
         \n\
         [Install]\n\
         WantedBy=multi-user.target\n",
        header_of(Component::Bff, "#")
    )
}

/// `private-ai-gateway.service`: pai-gateway, the OpenAI-compatible gateway.
/// Its static system user, hardened as the web service is (the same
/// directives, systemd.exec(5)), with no state directory and no writable
/// path. Shipped disabled: nothing enables it.
pub fn gateway_unit() -> String {
    format!(
        "{}# Local changes go in a drop-in: systemctl edit {GATEWAY_SERVICE}\n\
         \n\
         [Unit]\n\
         Description=Private AI Framework gateway\n\
         Wants=network-online.target\n\
         After=network-online.target\n\
         StartLimitIntervalSec=120\n\
         StartLimitBurst=12\n\
         \n\
         [Service]\n\
         Type=exec\n\
         ExecStart={GATEWAY_EXE}\n\
         User=private-ai-gateway\n\
         Group=private-ai-gateway\n\
         RuntimeDirectory=private-ai-gateway\n\
         ProtectSystem=strict\n\
         ProtectHome=yes\n\
         PrivateTmp=yes\n\
         RemoveIPC=yes\n\
         NoNewPrivileges=yes\n\
         RestrictSUIDSGID=yes\n\
         CapabilityBoundingSet=\n\
         PrivateDevices=yes\n\
         ProtectKernelTunables=yes\n\
         ProtectKernelModules=yes\n\
         ProtectControlGroups=yes\n\
         # glibc's getifaddrs, which the bind choice reads, needs AF_NETLINK\n\
         # (ARCHITECTURE.md, the bind section's \"Linux units\").\n\
         RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6 AF_NETLINK\n\
         # At the file's bounds the connections and the upstream sockets pass\n\
         # systemd's default soft limit of 1024 (ARCHITECTURE.md, \"The\n\
         # connections cap follows\", GQ2a).\n\
         LimitNOFILE=8192\n\
         Restart=on-failure\n\
         RestartSec=5\n\
         \n\
         [Install]\n\
         WantedBy=multi-user.target\n",
        header_of(Component::Gateway, "#")
    )
}

/// The sysusers.d entry of the gateway's user: no home, no shell, no group but
/// its own (the account the manager checks for `GatewayConfig`).
pub fn gateway_sysusers() -> String {
    format!(
        "{}\n\
         u private-ai-gateway - \"Private AI Framework gateway\"\n",
        header_of(Component::Gateway, "#")
    )
}

/// `gateway.ini` as shipped: the two keys with the values pai-gateway takes
/// when its file says nothing (`pai_core::gateway_cfg`), so the file loads and
/// states them. A conffile: its comments are the administrator's to keep.
fn gateway_config() -> String {
    "# The gateway's bootstrap (ARCHITECTURE.md, \"The gateway (R11\"): the address it\n\
     # listens on and where its backends come from. These are the defaults.\n\
     [Gateway]\n\
     Listen = 127.0.0.1:23600\n\
     Source = manager\n"
        .to_string()
}

/// The D-Bus policy of the manager's bus name.
pub fn dbus_policy() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN\"\n \
         \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n\
         <!--\n{}  Only root owns the name; everyone may call it, polkit decides in each call.\n-->\n\
         <busconfig>\n  \
           <policy user=\"root\">\n    \
             <allow own=\"{BUS_NAME}\"/>\n  \
           </policy>\n  \
           <policy context=\"default\">\n    \
             <allow send_destination=\"{BUS_NAME}\"/>\n  \
           </policy>\n\
         </busconfig>\n",
        header(" ")
    )
}

/// The polkit actions the manager checks.
pub fn polkit_policy() -> String {
    let action = |id: &str, description: &str, message: &str, defaults: [&str; 3]| {
        format!(
            "  <action id=\"org.privateai.manager.{id}\">\n    \
               <description>{description}</description>\n    \
               <message>{message}</message>\n    \
               <defaults>\n      \
                 <allow_any>{}</allow_any>\n      \
                 <allow_inactive>{}</allow_inactive>\n      \
                 <allow_active>{}</allow_active>\n    \
               </defaults>\n  \
             </action>\n",
            defaults[0], defaults[1], defaults[2]
        )
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE policyconfig PUBLIC \"-//freedesktop//DTD polkit Policy Configuration 1.0//EN\"\n\
         \"http://www.freedesktop.org/software/polkit/policyconfig-1.dtd\">\n\
         <!--\n{}-->\n\
         <policyconfig>\n  \
           <vendor>Private AI Framework</vendor>\n\
         {}{}{}\
         </policyconfig>\n",
        header(" "),
        action(
            "control",
            "Start, stop and restart the llama.cpp servers",
            "Authentication is required to start, stop or restart a llama.cpp server",
            ["auth_admin", "auth_admin", "yes"],
        ),
        action(
            "configure",
            "Change the configuration of the llama.cpp servers",
            "Authentication is required to change the configuration of the llama.cpp servers",
            ["no", "no", "no"],
        ),
        action(
            "tune",
            "Tune the model profiles of the llama.cpp servers",
            "Authentication is required to tune the model profiles of the llama.cpp servers",
            ["no", "no", "no"],
        ),
    )
}

/// The sysusers.d entry of the service user. The group `pai-automation`
/// is created empty: its members are added by the administrator, never by
/// a package (ARCHITECTURE.md "Unattended clients").
pub fn sysusers() -> String {
    format!(
        "{}\n\
         u private-ai - \"Private AI Framework\" /var/lib/private-ai\n\
         m private-ai render\n\
         m private-ai video\n\
         g {ADMIN_GROUP} -\n\
         g {AUTOMATION_GROUP} -\n",
        header("#")
    )
}

/// `private-ai-observer.socket`: the socket the bff connects to, mode 0660
/// under the bff's group, so only root and the bff's account connect
/// (ARCHITECTURE.md, "The observer (Linux)"). Enabled with the core beside
/// its service, which it also hands a file descriptor when systemd starts it
/// (systemd.service(5) `Sockets=`).
pub fn observer_socket() -> String {
    format!(
        "{}# Local changes go in a drop-in: systemctl edit {OBSERVER_SOCKET}\n\
         \n\
         [Unit]\n\
         Description=Private AI Framework log observer socket\n\
         \n\
         [Socket]\n\
         ListenStream=/run/private-ai-observer.sock\n\
         SocketUser=private-ai-observer\n\
         SocketGroup=private-ai-bff\n\
         SocketMode=0660\n\
         Accept=no\n\
         \n\
         [Install]\n\
         WantedBy=sockets.target\n",
        header("#")
    )
}

/// `private-ai-observer.service`: `pai-manager observer`, the journal reader
/// of the log screen, as the observer's static user in `systemd-journal` and
/// no other group. Runs on its own, enabled beside the manager:
/// `Restart=always` keeps it up through a crash and through a stop of the
/// manager, so the log stays readable and the samples have no hole when the
/// manager is down (ARCHITECTURE.md, "Always running, and the node's
/// metrics"). Started directly it still takes the socket from systemd, which
/// orders a service after its socket and passes its file descriptors
/// (systemd.service(5) `Sockets=`). Hardened (systemd.exec(5)).
pub fn observer_unit() -> String {
    format!(
        "{}# Local changes go in a drop-in: systemctl edit {OBSERVER_SERVICE}\n\
         \n\
         [Unit]\n\
         Description=Private AI Framework log observer\n\
         # The observer always runs: no start limit, a crash loop keeps\n\
         # retrying and never fails the unit for good (systemd.unit(5)).\n\
         StartLimitIntervalSec=0\n\
         \n\
         [Service]\n\
         Type=exec\n\
         User=private-ai-observer\n\
         SupplementaryGroups=systemd-journal\n\
         ExecStart={MANAGER_EXE} observer\n\
         ProtectSystem=strict\n\
         ProtectHome=yes\n\
         PrivateTmp=yes\n\
         PrivateDevices=yes\n\
         PrivateNetwork=yes\n\
         RestrictAddressFamilies=AF_UNIX\n\
         NoNewPrivileges=yes\n\
         MemoryMax=256M\n\
         TasksMax=64\n\
         # The metrics store lives here, private to the observer (M4, the\n\
         # history store; systemd.exec(5)).\n\
         StateDirectory=private-ai-observer\n\
         StateDirectoryMode=0700\n\
         # Any exit but `systemctl stop` restarts it after 2 s; with no start\n\
         # limit a crash loop keeps retrying and never fails the unit for\n\
         # good (systemd.service(5)).\n\
         Restart=always\n\
         RestartSec=2\n\
         \n\
         [Install]\n\
         WantedBy=multi-user.target\n",
        header("#")
    )
}

/// The sysusers.d entry of the observer's user: no home, no shell, no group
/// but its own (not `pai`, not `private-ai`, not `render`/`video`). It also
/// declares the bff's group, which the observer's socket names as its
/// `SocketGroup` and which only the bff's sysusers file would otherwise
/// create: a later `u private-ai-bff` reuses the group of the same name
/// (sysusers.d(5)), so a core-only install or a core configured before the
/// bff still has the group when the socket starts.
pub fn observer_sysusers() -> String {
    format!(
        "{}\n\
         u private-ai-observer - \"Private AI Framework log observer\"\n\
         g private-ai-bff -\n",
        header("#")
    )
}

/// The sysusers.d entry of the bff's user: no home, no shell, no group but
/// its own.
pub fn bff_sysusers() -> String {
    format!(
        "{}\n\
         u private-ai-bff - \"Private AI Framework web service\"\n",
        header_of(Component::Bff, "#")
    )
}

/// Deny the service user before granting any of the manager's three actions.
/// Administrators get `configure` and `tune`; automation gets `control` and
/// `tune`, regardless of session. Leave other `control` checks and unrelated
/// actions unhandled. See ARCHITECTURE.md "Headless `configure` and `tune` for `pai`".
pub fn polkit_rules() -> String {
    format!(
        "{}\n\
         polkit.addRule(function (action, subject) {{\n    \
             var configure = action.id == \"org.privateai.manager.configure\";\n    \
             var tune = action.id == \"org.privateai.manager.tune\";\n    \
             var control = action.id == \"org.privateai.manager.control\";\n    \
             if (!configure && !tune && !control) {{\n        \
                 return;\n    \
             }}\n    \
             if (subject.user == \"private-ai\") {{\n        \
                 return polkit.Result.NO;\n    \
             }}\n    \
             if (configure) {{\n        \
                 return subject.isInGroup(\"{ADMIN_GROUP}\")\n            \
                     ? polkit.Result.YES\n            \
                     : polkit.Result.NO;\n    \
             }}\n    \
             if (tune) {{\n        \
                 return subject.isInGroup(\"{ADMIN_GROUP}\")\n            \
                     || subject.isInGroup(\"{AUTOMATION_GROUP}\")\n            \
                     ? polkit.Result.YES\n            \
                     : polkit.Result.NO;\n    \
             }}\n    \
             if (subject.isInGroup(\"{AUTOMATION_GROUP}\")) {{\n        \
                 return polkit.Result.YES;\n    \
             }}\n\
         }});\n",
        header("//")
    )
}

/// Where the core package ships the PAM service of the web sign-in, under
/// the package root (the manager's `accounts::SERVICE`).
pub const PAM_SERVICE: &str = "etc/pam.d/private-ai";

/// The header of the PAM service: a conffile, kept by an upgrade once edited.
fn pam_header() -> String {
    format!(
        "#%PAM-1.0\n\
         # The web sign-in of the Private AI Framework (pai-manager). Installed by\n\
         # the {} package, generated by its package phase\n\
         # (xtask/src/linux/system_files.rs). A configuration file: an upgrade\n\
         # keeps a local edit.\n",
        Component::Core.package()
    )
}

/// The PAM service of the web sign-in in the `.deb`: Debian's common stacks.
pub fn pam_deb() -> String {
    format!(
        "{}@include common-auth\n\
         @include common-account\n",
        pam_header()
    )
}

/// The PAM service of the web sign-in in the `.rpm`: Fedora's and RHEL's
/// system-auth.
pub fn pam_rpm() -> String {
    format!(
        "{}auth       include      system-auth\n\
         account    include      system-auth\n",
        pam_header()
    )
}

/// Writes `text` as the PAM service under `root`, mode 0644.
fn write_pam(root: &Path, text: &str) -> Result<()> {
    let p = root.join(PAM_SERVICE);
    std::fs::create_dir_all(p.parent().unwrap())?;
    std::fs::write(&p, text).with_context(|| format!("writing {}", p.display()))?;
    set_mode(&p, 0o644)
}

/// Writes the `.rpm`-only files of package `c` under `root`: the core's PAM
/// service, over the `.deb` text a `.deb` build of the same tree may have
/// left.
pub fn write_rpm_files(root: &Path, c: Component) -> Result<()> {
    if c == Component::Core {
        write_pam(root, &pam_rpm())?;
    }
    Ok(())
}

/// Writes [`files`] under `stage`, mode 0644, and the target's
/// `multi-user.target.wants/` link, as a symlink to the unit beside it (a copy
/// of the text would drift from the unit; both formats pack a symlink).
pub fn stage(stage: &Path) -> Result<()> {
    for (rel, text) in files() {
        let p = stage.join(rel);
        std::fs::create_dir_all(p.parent().unwrap())?;
        std::fs::write(&p, text).with_context(|| format!("writing {}", p.display()))?;
        set_mode(&p, 0o644)?;
    }
    let link = stage.join(TARGET_LINK);
    std::fs::create_dir_all(link.parent().unwrap())?;
    let unit = TARGET_UNIT.rsplit('/').next().unwrap_or(TARGET_UNIT);
    std::os::unix::fs::symlink(Path::new("..").join(unit), &link)
        .with_context(|| format!("linking {}", link.display()))
}

/// The `.deb` maintainer scripts of a package, by name (`postinst`,
/// `prerm`, `postrm`); none for a package without system files.
pub fn deb_scripts(c: Component) -> Vec<(&'static str, String)> {
    if c == Component::Bff {
        return bff_deb_scripts();
    }
    if c == Component::Gateway {
        return gateway_deb_scripts();
    }
    if c == Component::Llama {
        return engine_deb_scripts();
    }
    if c != Component::Core {
        return Vec::new();
    }
    let head = format!("#!/bin/sh\nset -e\n{}\n", header("#"));
    // debhelper's autoscripts postinst-sysusers, postinst-systemd-enable and
    // postinst-systemd-restart, plus the bus policy reload. On an upgrade a
    // restart, not a start: the prerm of a release that did not stop the
    // manager before an upgrade left it running.
    // The home's traverse bit is only ever added (the tmpfiles line's `:`
    // leaves an existing home's mode alone): an earlier instance start left
    // it 0750, and an admin's 0700 becomes 0701, never narrowed.
    let tmpfiles = [
        deb_create_tmpfiles(CORE_TMPFILES_NAME, "\t"),
        "\tif [ -d \"$DPKG_ROOT/var/lib/private-ai\" ]; then\n\
         \tchmod o+x \"$DPKG_ROOT/var/lib/private-ai\" || true\n\
         \tfi\n"
            .to_string(),
        deb_create_tmpfiles(TMPFILES_NAME, "\t"),
    ]
    .concat();
    let postinst = format!(
        r#"{head}if [ "$1" = "configure" ] || [ "$1" = "abort-upgrade" ] || [ "$1" = "abort-deconfigure" ] || [ "$1" = "abort-remove" ] ; then
	systemd-sysusers ${{DPKG_ROOT:+--root="$DPKG_ROOT"}} private-ai.conf
	systemd-sysusers ${{DPKG_ROOT:+--root="$DPKG_ROOT"}} private-ai-observer.conf
	# The service user's home and the models folder, owned by the users just
	# created; the engine's entry is applied again here, as its own postinst does.
{tmpfiles}
	# was-enabled is true on a first install, false once disabled.
	if deb-systemd-helper --quiet was-enabled {MANAGER_SERVICE}; then
		deb-systemd-helper enable {MANAGER_SERVICE} >/dev/null || true
	else
		deb-systemd-helper update-state {MANAGER_SERVICE} >/dev/null || true
	fi
	# The observer's socket and its service are enabled with the core: the
	# service runs on its own beside the manager (ARCHITECTURE.md, "Always
	# running, and the node's metrics").
	if deb-systemd-helper --quiet was-enabled {OBSERVER_SOCKET}; then
		deb-systemd-helper enable {OBSERVER_SOCKET} >/dev/null || true
	else
		deb-systemd-helper update-state {OBSERVER_SOCKET} >/dev/null || true
	fi
	if deb-systemd-helper --quiet was-enabled {OBSERVER_SERVICE}; then
		deb-systemd-helper enable {OBSERVER_SERVICE} >/dev/null || true
	else
		deb-systemd-helper update-state {OBSERVER_SERVICE} >/dev/null || true
	fi

	if [ -d /run/systemd/system ]; then
		systemctl --system daemon-reload >/dev/null || true
		# The manager owns its name only once the bus has read the policy.
		{RELOAD_BUS} >/dev/null || true
		if [ -n "$2" ]; then
			deb-systemd-invoke restart {MANAGER_SERVICE} >/dev/null || true
		else
			deb-systemd-invoke start {MANAGER_SERVICE} >/dev/null || true
		fi
		if [ -n "$2" ]; then
			deb-systemd-invoke restart {OBSERVER_SOCKET} >/dev/null || true
		else
			deb-systemd-invoke start {OBSERVER_SOCKET} >/dev/null || true
		fi
		if [ -n "$2" ]; then
			deb-systemd-invoke restart {OBSERVER_SERVICE} >/dev/null || true
		else
			deb-systemd-invoke start {OBSERVER_SERVICE} >/dev/null || true
		fi
	fi
fi
"#,
        tmpfiles = tmpfiles,
    );
    // Stopped before its files are replaced, on upgrade as on removal.
    let prerm = format!(
        r#"{head}{STOPPING} ; then
	deb-systemd-invoke stop {MANAGER_SERVICE} >/dev/null || true
	deb-systemd-invoke stop {OBSERVER_SOCKET} >/dev/null || true
	deb-systemd-invoke stop {OBSERVER_SERVICE} >/dev/null || true
fi
"#
    );
    // postrm-systemd-reload-only and postrm-systemd. The configuration and
    // the service user's data are kept, even on purge, except the Hugging
    // Face account's two files in /etc/private-ai (hf.ini, hf-token), the
    // gateway's key hashes (gateway-keys.ini) and their .tmp leftovers of a
    // crash.
    let postrm = format!(
        r#"{head}if [ "$1" = remove ] && [ -d /run/systemd/system ] ; then
	systemctl --system daemon-reload >/dev/null || true
fi

if [ "$1" = "purge" ]; then
	rm -f "$DPKG_ROOT/etc/private-ai/hf.ini"
	rm -f "$DPKG_ROOT/etc/private-ai/hf-token"
	rm -f "$DPKG_ROOT/etc/private-ai/hf.ini.tmp"
	rm -f "$DPKG_ROOT/etc/private-ai/hf-token.tmp"
	rm -f "$DPKG_ROOT/etc/private-ai/gateway-keys.ini"
	rm -f "$DPKG_ROOT/etc/private-ai/gateway-keys.ini.tmp"
	if [ -x "/usr/bin/deb-systemd-helper" ]; then
		deb-systemd-helper purge {MANAGER_SERVICE} >/dev/null || true
		deb-systemd-helper purge {OBSERVER_SOCKET} >/dev/null || true
		deb-systemd-helper purge {OBSERVER_SERVICE} >/dev/null || true
	fi
fi
"#
    );
    vec![("postinst", postinst), ("prerm", prerm), ("postrm", postrm)]
}

/// The bff's `.deb` maintainer scripts: dh_installsysusers' and
/// dh_installsystemd's for one unit (postinst-sysusers,
/// postinst-systemd-enable, postinst-systemd-restart, prerm-systemd-restart,
/// postrm-systemd-reload-only, postrm-systemd).
fn bff_deb_scripts() -> Vec<(&'static str, String)> {
    let head = format!("#!/bin/sh\nset -e\n{}\n", header_of(Component::Bff, "#"));
    let port = INSTALL_LISTEN.port();
    let postinst = format!(
        r#"{head}if [ "$1" = "configure" ] || [ "$1" = "abort-upgrade" ] || [ "$1" = "abort-deconfigure" ] || [ "$1" = "abort-remove" ] ; then
	systemd-sysusers ${{DPKG_ROOT:+--root="$DPKG_ROOT"}} private-ai-bff.conf

	# A first install writes the web UI's address, never over a file or a link
	# already there (noclobber opens it with O_EXCL).
	if [ "$1" = "configure" ] && [ -z "$2" ]; then
		( umask 022 ; mkdir -p "$DPKG_ROOT/etc/private-ai" && set -C && printf '%s\n' '[Bff]' 'Bind = localhost' 'Port = {port}' > "$DPKG_ROOT/etc/private-ai/bff.ini" ) 2>/dev/null || true
	fi

	# was-enabled is true on a first install, false once disabled.
	if deb-systemd-helper --quiet was-enabled {BFF_SERVICE}; then
		deb-systemd-helper enable {BFF_SERVICE} >/dev/null || true
	else
		deb-systemd-helper update-state {BFF_SERVICE} >/dev/null || true
	fi

	if [ -d /run/systemd/system ]; then
		systemctl --system daemon-reload >/dev/null || true
		if [ -n "$2" ]; then
			deb-systemd-invoke restart {BFF_SERVICE} >/dev/null || true
		else
			deb-systemd-invoke start {BFF_SERVICE} >/dev/null || true
		fi
	fi
fi
"#
    );
    let prerm = format!(
        r#"{head}{STOPPING} ; then
	deb-systemd-invoke stop {BFF_SERVICE} >/dev/null || true
fi
"#
    );
    let postrm = format!(
        r#"{head}if [ "$1" = remove ] && [ -d /run/systemd/system ] ; then
	systemctl --system daemon-reload >/dev/null || true
fi

if [ "$1" = "purge" ]; then
	rm -f "$DPKG_ROOT/etc/private-ai/bff.ini"
	if [ -x "/usr/bin/deb-systemd-helper" ]; then
		deb-systemd-helper purge {BFF_SERVICE} >/dev/null || true
	fi
fi
"#
    );
    vec![("postinst", postinst), ("prerm", prerm), ("postrm", postrm)]
}

/// The gateway's `.deb` maintainer scripts. Its user is created; the unit is
/// reloaded and restarted on an upgrade only when it runs (`try-restart`), and
/// disabled and stopped on removal only, never on an upgrade. Nothing enables it.
fn gateway_deb_scripts() -> Vec<(&'static str, String)> {
    let head =
        "#!/bin/sh\nset -e\n# Generated by the package phase of private-ai-framework-gateway\n\
                # (xtask/src/linux/system_files.rs), not edited.\n";
    let postinst = format!(
        r#"{head}if [ "$1" = "configure" ] || [ "$1" = "abort-upgrade" ] || [ "$1" = "abort-deconfigure" ] || [ "$1" = "abort-remove" ] ; then
	systemd-sysusers ${{DPKG_ROOT:+--root="$DPKG_ROOT"}} private-ai-gateway.conf

	if [ -d /run/systemd/system ]; then
		systemctl --system daemon-reload >/dev/null || true
		if [ -n "$2" ]; then
			systemctl --system try-restart {GATEWAY_SERVICE} >/dev/null || true
		fi
	fi
fi
"#
    );
    let prerm = format!(
        r#"{head}if [ -z "$DPKG_ROOT" ] && [ "$1" = remove ] ; then
	systemctl --system disable {GATEWAY_SERVICE} >/dev/null || true
fi
if [ -z "$DPKG_ROOT" ] && [ "$1" = remove ] && [ -d /run/systemd/system ] ; then
	deb-systemd-invoke stop {GATEWAY_SERVICE} >/dev/null || true
fi
"#
    );
    let postrm = format!(
        r#"{head}if [ "$1" = remove ] && [ -d /run/systemd/system ] ; then
	systemctl --system daemon-reload >/dev/null || true
fi
"#
    );
    vec![("postinst", postinst), ("prerm", prerm), ("postrm", postrm)]
}

/// The test that opens a prerm's stop: before the package's files are
/// replaced (deb-prerm(5): `upgrade`, `remove`, `deconfigure`), never in a
/// chroot install or without systemd running.
const STOPPING: &str = r#"if [ -z "$DPKG_ROOT" ] && { [ "$1" = upgrade ] || [ "$1" = remove ] || [ "$1" = deconfigure ] ; } && [ -d /run/systemd/system ]"#;

/// Records the active instances in [`RECORD`], one unit per line, and stops
/// them: the body of the engine's prerm and `.rpm` %pre.
fn record_and_stop_instances(indent: &str) -> String {
    format!(
        "{indent}systemctl list-units --plain --no-legend --state=active {INSTANCES} | while read -r unit _; do echo \"$unit\"; done > {RECORD} || true\n\
         {indent}systemctl stop {INSTANCES} >/dev/null || true\n"
    )
}

/// Starts each instance [`RECORD`] names: the body of the engine's postinst
/// and `.rpm` %posttrans.
fn start_recorded_instances(indent: &str) -> String {
    format!(
        "{indent}if [ -f {RECORD} ]; then\n\
         {indent}\twhile read -r unit; do\n\
         {indent}\t\tsystemctl start \"$unit\" >/dev/null || true\n\
         {indent}\tdone < {RECORD}\n\
         {indent}fi\n"
    )
}

/// Copies each shipped default into [`ENGINE_ETC`] when it is missing, never
/// over an existing file: the server file 0640 with the group private-ai
/// once that group exists (the core package creates it), else 0644 root:root
/// until the manager's first write; the model profiles and the instance
/// record 0644, as none of them holds a secret. The server file, the record
/// and the instance profile pool are copied only when the record is missing,
/// and the server file only when it is absent too: a pool alone
/// hands the migration a written `[default]` with no entries, and
/// `migrate_model` keeps a profile already written
/// (`profile_is_written`) while it strips the moved keys from `models.ini`,
/// so `default`'s placement keys are lost (ARCHITECTURE.md IP8). With
/// `chroot` (the `.deb`), every
/// path is under `$DPKG_ROOT` and a chroot install asks the host for no
/// group: the server file is copied 0644 there.
fn copy_missing_defaults(indent: &str, chroot: bool) -> String {
    let server = "server@default.ini";
    let model_profiles = "models.ini";
    let pool = "instance-profiles.ini";
    let instances = "instances.ini";
    let (root, host) = if chroot {
        ("$DPKG_ROOT", r#"[ -z "$DPKG_ROOT" ] && "#)
    } else {
        ("", "")
    };
    let etc = format!("\"{root}{ENGINE_ETC}\"");
    let share = format!("\"{root}{ENGINE_DEFAULTS}\"");
    format!(
        "{indent}install -d -m 0755 {etc}\n\
         {indent}if [ ! -e {etc}/{instances} ]; then\n\
         {indent}\tif [ ! -e {etc}/{server} ]; then\n\
         {indent}\t\tif {host}getent group private-ai >/dev/null; then\n\
         {indent}\t\t\tinstall -m 0640 -g private-ai {share}/{server} {etc}/{server}\n\
         {indent}\t\telse\n\
         {indent}\t\t\tinstall -m 0644 {share}/{server} {etc}/{server}\n\
         {indent}\t\tfi\n\
         {indent}\tfi\n\
         {indent}\tinstall -m 0644 {share}/{instances} {etc}/{instances}\n\
         {indent}\tif [ ! -e {etc}/{pool} ]; then\n\
         {indent}\t\tinstall -m 0644 {share}/{pool} {etc}/{pool}\n\
         {indent}\tfi\n\
         {indent}fi\n\
         {indent}if [ ! -e {etc}/{model_profiles} ]; then\n\
         {indent}\tinstall -m 0644 {share}/{model_profiles} {etc}/{model_profiles}\n\
         {indent}fi\n"
    )
}

/// The engine's `.deb` maintainer scripts: its running instances recorded
/// and stopped before its files are replaced, and started again, each by
/// name, once the new files are in place; the record forgotten on removal.
/// On configure the missing defaults are copied first; a purge deletes the
/// engine's configuration and the instances' enablement links (dangling by
/// then: deb-systemd-helper knows no instance the manager enabled), a
/// removal keeps both.
fn engine_deb_scripts() -> Vec<(&'static str, String)> {
    let head = format!("#!/bin/sh\nset -e\n{}\n", header_of(Component::Llama, "#"));
    let postinst = format!(
        r#"{head}if [ "$1" = "configure" ] || [ "$1" = "abort-upgrade" ] || [ "$1" = "abort-deconfigure" ] || [ "$1" = "abort-remove" ] ; then
	if [ "$1" = "configure" ]; then
{copy}{tmpfiles}	fi
	if [ -d /run/systemd/system ]; then
		systemctl --system daemon-reload >/dev/null || true
{start}	fi
	if [ -z "$DPKG_ROOT" ]; then
		rm -f {RECORD}
	fi
fi
"#,
        copy = copy_missing_defaults("\t\t", true),
        tmpfiles = deb_create_tmpfiles(TMPFILES_NAME, "\t\t"),
        start = start_recorded_instances("\t\t")
    );
    let prerm = format!(
        "{head}{STOPPING} ; then\n{}fi\n",
        record_and_stop_instances("\t")
    );
    let postrm = format!(
        r#"{head}if [ "$1" = remove ]; then
	rm -f {RECORD}
	if [ -d /run/systemd/system ]; then
		systemctl --system daemon-reload >/dev/null || true
	fi
fi

if [ "$1" = "purge" ]; then
	rm -rf "$DPKG_ROOT{ENGINE_ETC}"
	rm -f "$DPKG_ROOT{INSTANCE_LINKS}"*.service
fi
"#
    );
    vec![("postinst", postinst), ("prerm", prerm), ("postrm", postrm)]
}

/// Writes [`deb_scripts`] into `root/DEBIAN`, mode 0755, and the conffiles
/// of the core (its PAM service, with the `.deb` text) and of the gateway
/// (`gateway.ini`), declared in `DEBIAN/conffiles`.
pub fn write_deb_scripts(root: &Path, c: Component) -> Result<()> {
    let scripts = deb_scripts(c);
    if scripts.is_empty() {
        return Ok(());
    }
    let dir = root.join("DEBIAN");
    std::fs::create_dir_all(&dir)?;
    for (name, text) in scripts {
        let p = dir.join(name);
        std::fs::write(&p, text).with_context(|| format!("writing {}", p.display()))?;
        set_mode(&p, 0o755)?;
    }
    if c == Component::Core {
        write_pam(root, &pam_deb())?;
        let p = dir.join("conffiles");
        std::fs::write(&p, format!("/{PAM_SERVICE}\n"))
            .with_context(|| format!("writing {}", p.display()))?;
        set_mode(&p, 0o644)?;
    }
    if c == Component::Gateway {
        let p = dir.join("conffiles");
        std::fs::write(&p, format!("/{GATEWAY_CONFIG}\n"))
            .with_context(|| format!("writing {}", p.display()))?;
        set_mode(&p, 0o644)?;
    }
    Ok(())
}

/// The `.deb` Depends the maintainer scripts need, empty when none.
pub fn deb_depends(c: Component) -> &'static str {
    // What dh_installsysusers adds for systemd-sysusers; deb-systemd-helper
    // and deb-systemd-invoke come with init-system-helpers, which is Essential.
    if matches!(c, Component::Core | Component::Bff | Component::Gateway) {
        "systemd | systemd-standalone-sysusers | systemd-sysusers"
    } else {
        ""
    }
}

/// The `.rpm` scriptlets of a package (`%post`, `%preun`, `%postun`,
/// `%posttrans`), empty for a package without system files.
pub fn rpm_scriptlets(c: Component) -> String {
    if c == Component::Bff {
        return bff_rpm_scriptlets();
    }
    if c == Component::Gateway {
        return gateway_rpm_scriptlets();
    }
    if c == Component::Llama {
        return engine_rpm_scriptlets();
    }
    if c != Component::Core {
        return String::new();
    }
    // Fedora's systemd macros (systemd's src/rpm/macros.systemd.in) written
    // out, since they are not defined where the packages are built. The
    // manager is stopped in the new package's %pre on an upgrade, enabled
    // on the first install, and (re)started in %posttrans, once the old
    // package's files are gone; the observer's service is stopped in the
    // same %pre. The observer's socket and service are enabled on the first
    // install and on an upgrade that ships them, unless masked, and
    // (re)started in %posttrans when enabled.
    format!(
        r#"%pre
if [ $1 -ge 2 ] && [ -d /run/systemd/system ]; then
    systemctl stop {MANAGER_SERVICE} || :
    systemctl stop {OBSERVER_SERVICE} || :
fi

%post
systemd-sysusers private-ai.conf || :
systemd-sysusers private-ai-observer.conf || :
systemd-tmpfiles --create private-ai.conf || :
[ ! -d /var/lib/private-ai ] || chmod o+x /var/lib/private-ai || :
if [ $1 -eq 1 ]; then
    systemctl enable {MANAGER_SERVICE} || :
fi
# The observer's socket and service are enabled on the first install and on
# an upgrade from a release without them (an upgrade is `$1 -eq 2`), unless
# an administrator has masked them: a mask is the administrator's off
# switch, while `disable` alone would be undone at the next upgrade.
if [ "$(systemctl is-enabled {OBSERVER_SOCKET} 2>/dev/null)" != "masked" ]; then
    systemctl enable {OBSERVER_SOCKET} || :
fi
if [ "$(systemctl is-enabled {OBSERVER_SERVICE} 2>/dev/null)" != "masked" ]; then
    systemctl enable {OBSERVER_SERVICE} || :
fi

%preun
if [ $1 -eq 0 ]; then
    if [ -d /run/systemd/system ]; then
        systemctl disable --now {MANAGER_SERVICE} || :
    else
        systemctl disable {MANAGER_SERVICE} || :
    fi
    if [ -d /run/systemd/system ]; then
        systemctl disable --now {OBSERVER_SOCKET} || :
        systemctl disable --now {OBSERVER_SERVICE} || :
    else
        systemctl disable {OBSERVER_SOCKET} || :
        systemctl disable {OBSERVER_SERVICE} || :
    fi
fi

%postun
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload || :
fi
if [ $1 -eq 0 ]; then
    rm -f /etc/private-ai/hf.ini
    rm -f /etc/private-ai/hf-token
    rm -f /etc/private-ai/hf.ini.tmp
    rm -f /etc/private-ai/hf-token.tmp
    rm -f /etc/private-ai/gateway-keys.ini
    rm -f /etc/private-ai/gateway-keys.ini.tmp
fi

%posttrans
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload || :
    {RELOAD_BUS} || :
    if systemctl is-enabled --quiet {MANAGER_SERVICE}; then
        systemctl restart {MANAGER_SERVICE} || :
    fi
    if systemctl is-enabled --quiet {OBSERVER_SOCKET}; then
        systemctl restart {OBSERVER_SOCKET} || :
    fi
    if systemctl is-enabled --quiet {OBSERVER_SERVICE}; then
        systemctl restart {OBSERVER_SERVICE} || :
    fi
fi

"#
    )
}

/// The bff's `.rpm` scriptlets, the manager's shape for one unit: stopped
/// on an upgrade, its user created, enabled on the first install, restarted
/// in %posttrans when enabled.
fn bff_rpm_scriptlets() -> String {
    let port = INSTALL_LISTEN.port();
    format!(
        r#"%pre
if [ $1 -ge 2 ] && [ -d /run/systemd/system ]; then
    systemctl stop {BFF_SERVICE} || :
fi

%post
systemd-sysusers private-ai-bff.conf || :
if [ $1 -eq 1 ]; then
    # The web UI's address, never over a file or a link already there
    # (noclobber opens it with O_EXCL).
    ( umask 022 ; mkdir -p /etc/private-ai && set -C && printf '%s\n' '[Bff]' 'Bind = localhost' 'Port = {port}' > /etc/private-ai/bff.ini ) 2>/dev/null || :
    systemctl enable {BFF_SERVICE} || :
fi

%preun
if [ $1 -eq 0 ]; then
    systemctl disable --now {BFF_SERVICE} || :
fi

%postun
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload || :
fi

%posttrans
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload || :
    if systemctl is-enabled --quiet {BFF_SERVICE}; then
        systemctl restart {BFF_SERVICE} || :
    fi
fi

"#
    )
}

/// The gateway's `.rpm` scriptlets: its user created, nothing enabled; an
/// upgrade restarts it in %posttrans when it runs, and the removal stops it.
fn gateway_rpm_scriptlets() -> String {
    format!(
        r#"%pre
# An upgrade keeps the gateway running: %posttrans restarts it when it is active.

%post
systemd-sysusers private-ai-gateway.conf || :

%preun
if [ $1 -eq 0 ]; then
    systemctl disable --now {GATEWAY_SERVICE} || :
fi

%postun
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload || :
fi

%posttrans
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload || :
    systemctl try-restart {GATEWAY_SERVICE} || :
fi

"#
    )
}

/// The engine's `.rpm` scriptlets. On an upgrade the new package's %pre
/// records the running instances and stops them (the old %preun runs only
/// after the new files are in place), and %posttrans starts the recorded
/// ones again, after the missing defaults are copied; the last removal stops
/// and disables them (no enablement link left dangling) and keeps the
/// configuration.
fn engine_rpm_scriptlets() -> String {
    format!(
        r#"%pre
if [ $1 -ge 2 ] && [ -d /run/systemd/system ]; then
{record}fi

%preun
if [ $1 -eq 0 ]; then
    if [ -d /run/systemd/system ]; then
        systemctl stop {INSTANCES} || :
    fi
    for link in {INSTANCE_LINKS}*.service; do
        [ -L "$link" ] || continue
        systemctl --no-reload disable "${{link##*/}}" || :
    done
fi

%postun
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload || :
fi

%posttrans
{copy}systemd-tmpfiles --create {TMPFILES_NAME} || :
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload || :
{start}fi
rm -f {RECORD}

"#,
        copy = copy_missing_defaults("    ", false),
        record = record_and_stop_instances("    "),
        start = start_recorded_instances("    ")
    )
}

#[cfg(test)]
#[path = "system_files_tests.rs"]
mod tests;
