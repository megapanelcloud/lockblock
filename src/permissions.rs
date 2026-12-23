//! The permission nodes.

use soulshale_plugin::PermissionDefault;

/// Creates protections.
pub const PROTECT: &str = "lockblock.protect";
/// Creates protections of containers.
pub const PROTECT_CONTAINER: &str = "lockblock.protect.container";
/// Creates protections of doors.
pub const PROTECT_DOOR: &str = "lockblock.protect.door";
/// Creates protections of attachables.
pub const PROTECT_ATTACHABLE: &str = "lockblock.protect.attachable";
/// Changes lines of own signs with the command.
pub const EDIT: &str = "lockblock.edit";
/// Looks up who a block belongs to.
pub const INFO: &str = "lockblock.info";
/// Uses everybody's protected blocks.
pub const BYPASS: &str = "lockblock.bypass";
/// Breaks and changes everybody's protections.
pub const ADMIN: &str = "lockblock.admin";
/// Reads the config again.
pub const RELOAD: &str = "lockblock.reload";
/// Followed by a group's name: membership in the group of a `[name]` line.
pub const GROUP: &str = "lockblock.group.";
/// Followed by a group's name: leadership of the group of a `+name+` line.
pub const LEADER: &str = "lockblock.leader.";

/// Every fixed node and who has it when nobody says otherwise.
pub const ALL: [(&str, PermissionDefault); 9] = [
    (PROTECT, PermissionDefault::True),
    (PROTECT_CONTAINER, PermissionDefault::True),
    (PROTECT_DOOR, PermissionDefault::True),
    (PROTECT_ATTACHABLE, PermissionDefault::True),
    (EDIT, PermissionDefault::True),
    (INFO, PermissionDefault::True),
    (BYPASS, PermissionDefault::Op),
    (ADMIN, PermissionDefault::Op),
    (RELOAD, PermissionDefault::Op),
];
