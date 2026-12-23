# Platform parity

This matrix tracks application capabilities for Linux, macOS and Windows.
The [platform parity board](https://github.com/users/guirossibrum/projects/27)
tracks the gaps. Live rows refer to the USB-capable build where available and exclude Rig Check Practice and passive USB inventory. The [release profiles](../release-build.md#packaged-device-routes)
describe what ships in each package.

**hardware-tested** records the named person's run on the route and action
shown. **offline only** points to offline evidence for the stated scope. **switch closed** names the applicable switch in the
[generated switch state](../switch-state.md). **missing** points to the
tracking issue or marks a new gap as **NEW**. Rows cover applicable functions. Bank names and String Volume Setup are legacy Variax operations.
Shared native dialogs and session log export appear under Packaging and installation.

Evidence comes from [RouteCaps](../../crates/line6-devices/src/session/route_caps.rs), native adapters and the [status ledger](../status.md).

## Variax 300/600

Standalone Line 6 Variax USB Interface. Windows uses WinUSB with the Zadig-installed driver. Built-in installation is tracked in [#645](https://github.com/guirossibrum/VariaxWorkbench/issues/645). The 300/600 Windows paths, including Write to device and Sync, are untested on hardware.

| Function | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Connect and identify | **offline only** [#451](https://github.com/guirossibrum/VariaxWorkbench/issues/451) | **offline only** [#451](https://github.com/guirossibrum/VariaxWorkbench/issues/451) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) |
| Current read | **offline only** [#451](https://github.com/guirossibrum/VariaxWorkbench/issues/451) | **offline only** [#451](https://github.com/guirossibrum/VariaxWorkbench/issues/451) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) |
| Library backup | **offline only** [#451](https://github.com/guirossibrum/VariaxWorkbench/issues/451) | **offline only** [#451](https://github.com/guirossibrum/VariaxWorkbench/issues/451) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) |
| Live editing | **offline only** [#451](https://github.com/guirossibrum/VariaxWorkbench/issues/451) | **offline only** [#451](https://github.com/guirossibrum/VariaxWorkbench/issues/451) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) |
| Write to device | **offline only** [#451](https://github.com/guirossibrum/VariaxWorkbench/issues/451) | **offline only** [#436](https://github.com/guirossibrum/VariaxWorkbench/issues/436) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) |
| Sync | **offline only** [#451](https://github.com/guirossibrum/VariaxWorkbench/issues/451) | **offline only** [#436](https://github.com/guirossibrum/VariaxWorkbench/issues/436) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) |
| Bank names | **offline only** [#461](https://github.com/guirossibrum/VariaxWorkbench/issues/461) | **offline only** [#461](https://github.com/guirossibrum/VariaxWorkbench/issues/461) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) |
| String Volume Setup | **offline only** [#206](https://github.com/guirossibrum/VariaxWorkbench/issues/206) | **offline only** [#206](https://github.com/guirossibrum/VariaxWorkbench/issues/206) | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262) |
| Rig Check device steps | **missing** standalone route, **NEW** | **missing** standalone route, **NEW** | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262) |
| Device Check | **offline only** [#451](https://github.com/guirossibrum/VariaxWorkbench/issues/451) | **offline only** [#451](https://github.com/guirossibrum/VariaxWorkbench/issues/451) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) |
| File actions | **offline only** [#633](https://github.com/guirossibrum/VariaxWorkbench/issues/633) | **offline only** [#633](https://github.com/guirossibrum/VariaxWorkbench/issues/633) | **offline only** [#633](https://github.com/guirossibrum/VariaxWorkbench/issues/633) |
| Reconnect | **offline only** [#636](https://github.com/guirossibrum/VariaxWorkbench/issues/636) | **offline only** [#636](https://github.com/guirossibrum/VariaxWorkbench/issues/636) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) |
| Device CLI | **offline only** [#451](https://github.com/guirossibrum/VariaxWorkbench/issues/451) | **missing** native library read and write commands, **NEW** | **offline only** identity, current read and backup. Library read/write commands are Linux-only, [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) |

## Variax 500/700

The read-only profile admits the exact Variax 500 identity (family 7, member 0, firmware 3.10) on the standalone USB Interface on all three systems and over PODxt Live VDI on Linux and macOS. Windows hardware evidence comes from a contributor’s pre-merge CLI run ([PR #639](https://github.com/guirossibrum/VariaxWorkbench/pull/639), [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530)). The merged Windows app run and physical 700 coverage remain pending.

| Function | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Connect and identify | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) | **hardware-tested** gtrdrumsplayerduarte, Windows 11 CLI on a Variax 500, [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) |
| Current read | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) | **hardware-tested** gtrdrumsplayerduarte, Windows 11 CLI on a Variax 500, [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) |
| Library backup | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) | **hardware-tested** gtrdrumsplayerduarte, Windows 11 CLI on a Variax 500, [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) |
| Live editing | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) |
| Write to device | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) |
| Sync | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) |
| Bank names | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) |
| String Volume Setup | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) |
| Rig Check | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) | **missing** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976020007) |
| Device Check | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) |
| File actions | **offline only** targeted preset inspection and renderer proxies, [#549](https://github.com/guirossibrum/VariaxWorkbench/issues/549) | **offline only** targeted preset inspection and renderer proxies, [#549](https://github.com/guirossibrum/VariaxWorkbench/issues/549) | **offline only** targeted preset inspection and renderer proxies, [#549](https://github.com/guirossibrum/VariaxWorkbench/issues/549) |
| Reconnect | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) |
| Device CLI | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) | **offline only** [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) | **hardware-tested** gtrdrumsplayerduarte, Windows 11 CLI on a Variax 500, [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262#issuecomment-7976019530) |

## Variax Bass

| Function | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Connect and identify | **offline only** identity naming, [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **offline only** identity naming, [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#643](https://github.com/guirossibrum/VariaxWorkbench/issues/643) |
| Current read | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) |
| Library backup | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) |
| Live editing | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) |
| Write to device | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) |
| Sync | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) |
| Bank names | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) |
| String Volume Setup | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) |
| Rig Check | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) |
| Device Check | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) |
| File actions | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) |
| Reconnect | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) |
| Device CLI | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) | **missing** [#620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) |

## PODxt Live

| Function | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Connect and identify | **hardware-tested** owner, [#254](https://github.com/guirossibrum/VariaxWorkbench/issues/254) | **hardware-tested** owner, [#297](https://github.com/guirossibrum/VariaxWorkbench/issues/297) | **missing** [#642](https://github.com/guirossibrum/VariaxWorkbench/issues/642), driver installation [#645](https://github.com/guirossibrum/VariaxWorkbench/issues/645) |
| Current read | **hardware-tested** owner, [#254](https://github.com/guirossibrum/VariaxWorkbench/issues/254) | **hardware-tested** owner, [#297](https://github.com/guirossibrum/VariaxWorkbench/issues/297) | **missing** [#642](https://github.com/guirossibrum/VariaxWorkbench/issues/642) |
| Library backup | **hardware-tested** owner, [#153](https://github.com/guirossibrum/VariaxWorkbench/issues/153) | **hardware-tested** owner, [#297](https://github.com/guirossibrum/VariaxWorkbench/issues/297) | **missing** [#642](https://github.com/guirossibrum/VariaxWorkbench/issues/642) |
| Live editing | **hardware-tested** owner, probe edit and undo, [#221](https://github.com/guirossibrum/VariaxWorkbench/issues/221) | **offline only** held edits, [#588](https://github.com/guirossibrum/VariaxWorkbench/issues/588) | **missing** [#642](https://github.com/guirossibrum/VariaxWorkbench/issues/642) |
| Write to device | **offline only** Rig Check store, [#259](https://github.com/guirossibrum/VariaxWorkbench/issues/259) | **hardware-tested** owner, Rig Check store, [#297](https://github.com/guirossibrum/VariaxWorkbench/issues/297) | **missing** [#642](https://github.com/guirossibrum/VariaxWorkbench/issues/642) |
| Sync | **offline only** [#394](https://github.com/guirossibrum/VariaxWorkbench/issues/394) | **offline only** [#394](https://github.com/guirossibrum/VariaxWorkbench/issues/394) | **missing** [#642](https://github.com/guirossibrum/VariaxWorkbench/issues/642) |
| Rig Check | **offline only** scripted catalogue, [#267](https://github.com/guirossibrum/VariaxWorkbench/issues/267) | **hardware-tested** owner, 35-pass continuation, [#297](https://github.com/guirossibrum/VariaxWorkbench/issues/297) | **missing** [#642](https://github.com/guirossibrum/VariaxWorkbench/issues/642) |
| Device Check | **hardware-tested** owner, [#150](https://github.com/guirossibrum/VariaxWorkbench/issues/150) | **offline only** [#274](https://github.com/guirossibrum/VariaxWorkbench/issues/274) | **missing** [#642](https://github.com/guirossibrum/VariaxWorkbench/issues/642) |
| File actions | **offline only** [#573](https://github.com/guirossibrum/VariaxWorkbench/issues/573) | **offline only** [#573](https://github.com/guirossibrum/VariaxWorkbench/issues/573) | **offline only** [#573](https://github.com/guirossibrum/VariaxWorkbench/issues/573) |
| Reconnect | **offline only** [#636](https://github.com/guirossibrum/VariaxWorkbench/issues/636) | **offline only** [#636](https://github.com/guirossibrum/VariaxWorkbench/issues/636) | **missing** [#642](https://github.com/guirossibrum/VariaxWorkbench/issues/642) |
| Device CLI | **offline only** [#596](https://github.com/guirossibrum/VariaxWorkbench/issues/596) | **offline only** [#588](https://github.com/guirossibrum/VariaxWorkbench/issues/588) | **missing** [#642](https://github.com/guirossibrum/VariaxWorkbench/issues/642) |
| Diagnostic whole-tone Resend | **switch closed** [`WHOLE_TONE_SEND_APPROVED`](../switch-state.md) | **switch closed** [`WHOLE_TONE_SEND_APPROVED`](../switch-state.md) | **missing** [#642](https://github.com/guirossibrum/VariaxWorkbench/issues/642) |

## Variax through the PODxt Live VDI

Variax 300/600 route on USB interface 1. Linux uses scoped library Sync and macOS uses a held session. Owner evidence is from a Variax 600. See the 500/700 table for the read-only profile. Windows relay support depends on the PODxt Live route ([#642](https://github.com/guirossibrum/VariaxWorkbench/issues/642)) and is tracked in [#643](https://github.com/guirossibrum/VariaxWorkbench/issues/643). Built-in driver installation is tracked in [#645](https://github.com/guirossibrum/VariaxWorkbench/issues/645).

| Function | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Connect and identify | **hardware-tested** owner, [#238](https://github.com/guirossibrum/VariaxWorkbench/issues/238) | **hardware-tested** owner, [#297](https://github.com/guirossibrum/VariaxWorkbench/issues/297) | **missing** [#643](https://github.com/guirossibrum/VariaxWorkbench/issues/643) |
| Current read | **hardware-tested** owner, [#238](https://github.com/guirossibrum/VariaxWorkbench/issues/238) | **hardware-tested** owner, [#297](https://github.com/guirossibrum/VariaxWorkbench/issues/297) | **missing** [#643](https://github.com/guirossibrum/VariaxWorkbench/issues/643) |
| Library backup | **hardware-tested** owner, [#236](https://github.com/guirossibrum/VariaxWorkbench/issues/236) | **hardware-tested** owner, [#297](https://github.com/guirossibrum/VariaxWorkbench/issues/297) | **missing** [#643](https://github.com/guirossibrum/VariaxWorkbench/issues/643) |
| Live editing | **hardware-tested** owner, working-buffer audition, [#176](https://github.com/guirossibrum/VariaxWorkbench/issues/176) | **offline only** paired session, [#593](https://github.com/guirossibrum/VariaxWorkbench/issues/593) | **missing** [#643](https://github.com/guirossibrum/VariaxWorkbench/issues/643) |
| Write to device | **hardware-tested** owner, store and restore ladder, [#238](https://github.com/guirossibrum/VariaxWorkbench/issues/238) | **hardware-tested** owner, Rig Check store, [#297](https://github.com/guirossibrum/VariaxWorkbench/issues/297) | **missing** [#643](https://github.com/guirossibrum/VariaxWorkbench/issues/643) |
| Sync | **offline only** [#205](https://github.com/guirossibrum/VariaxWorkbench/issues/205) | **offline only** [#436](https://github.com/guirossibrum/VariaxWorkbench/issues/436) | **missing** [#643](https://github.com/guirossibrum/VariaxWorkbench/issues/643) |
| Bank names | **offline only** [#461](https://github.com/guirossibrum/VariaxWorkbench/issues/461) | **offline only** [#461](https://github.com/guirossibrum/VariaxWorkbench/issues/461) | **missing** [#643](https://github.com/guirossibrum/VariaxWorkbench/issues/643) |
| String Volume Setup | **offline only** [#593](https://github.com/guirossibrum/VariaxWorkbench/issues/593) | **offline only** [#593](https://github.com/guirossibrum/VariaxWorkbench/issues/593) | **missing** [#643](https://github.com/guirossibrum/VariaxWorkbench/issues/643) |
| Rig Check | **offline only** scripted catalogue, [#267](https://github.com/guirossibrum/VariaxWorkbench/issues/267) | **hardware-tested** owner, 35-pass continuation, [#297](https://github.com/guirossibrum/VariaxWorkbench/issues/297) | **missing** [#643](https://github.com/guirossibrum/VariaxWorkbench/issues/643) |
| Device Check | **hardware-tested** owner, [#150](https://github.com/guirossibrum/VariaxWorkbench/issues/150) | **offline only** [#274](https://github.com/guirossibrum/VariaxWorkbench/issues/274) | **missing** [#643](https://github.com/guirossibrum/VariaxWorkbench/issues/643) |
| File actions | **offline only** [#633](https://github.com/guirossibrum/VariaxWorkbench/issues/633) | **offline only** [#633](https://github.com/guirossibrum/VariaxWorkbench/issues/633) | **offline only** [#633](https://github.com/guirossibrum/VariaxWorkbench/issues/633) |
| Reconnect | **offline only** [#636](https://github.com/guirossibrum/VariaxWorkbench/issues/636) | **offline only** [#636](https://github.com/guirossibrum/VariaxWorkbench/issues/636) | **missing** [#643](https://github.com/guirossibrum/VariaxWorkbench/issues/643) |
| Device CLI | **offline only** [#379](https://github.com/guirossibrum/VariaxWorkbench/issues/379) | **missing** native library read and write commands, **NEW** | **missing** [#643](https://github.com/guirossibrum/VariaxWorkbench/issues/643) |

## Spider V30

| Function | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Connect and identify | **hardware-tested** owner, build 1152, [#542](https://github.com/guirossibrum/VariaxWorkbench/issues/542#issuecomment-7930126398) | **missing** [#542](https://github.com/guirossibrum/VariaxWorkbench/issues/542) | **missing** [#542](https://github.com/guirossibrum/VariaxWorkbench/issues/542) |
| Current read | **missing** [#542](https://github.com/guirossibrum/VariaxWorkbench/issues/542) | **missing** [#542](https://github.com/guirossibrum/VariaxWorkbench/issues/542) | **missing** [#542](https://github.com/guirossibrum/VariaxWorkbench/issues/542) |
| Library backup | **missing** [#544](https://github.com/guirossibrum/VariaxWorkbench/issues/544) | **missing** [#544](https://github.com/guirossibrum/VariaxWorkbench/issues/544) | **missing** [#544](https://github.com/guirossibrum/VariaxWorkbench/issues/544) |
| Live editing | **missing** [#546](https://github.com/guirossibrum/VariaxWorkbench/issues/546) | **missing** [#546](https://github.com/guirossibrum/VariaxWorkbench/issues/546) | **missing** [#546](https://github.com/guirossibrum/VariaxWorkbench/issues/546) |
| Write to device | **missing** [#546](https://github.com/guirossibrum/VariaxWorkbench/issues/546) | **missing** [#546](https://github.com/guirossibrum/VariaxWorkbench/issues/546) | **missing** [#546](https://github.com/guirossibrum/VariaxWorkbench/issues/546) |
| Sync | **missing** [#546](https://github.com/guirossibrum/VariaxWorkbench/issues/546) | **missing** [#546](https://github.com/guirossibrum/VariaxWorkbench/issues/546) | **missing** [#546](https://github.com/guirossibrum/VariaxWorkbench/issues/546) |
| Rig Check identity | **offline only** [#628](https://github.com/guirossibrum/VariaxWorkbench/issues/628) | **missing** [#542](https://github.com/guirossibrum/VariaxWorkbench/issues/542) | **missing** [#542](https://github.com/guirossibrum/VariaxWorkbench/issues/542) |
| Device Check | **missing** guided Spider identity, **NEW** | **missing** [#542](https://github.com/guirossibrum/VariaxWorkbench/issues/542) | **missing** [#542](https://github.com/guirossibrum/VariaxWorkbench/issues/542) |
| File actions | **missing** [#544](https://github.com/guirossibrum/VariaxWorkbench/issues/544) | **missing** [#544](https://github.com/guirossibrum/VariaxWorkbench/issues/544) | **missing** [#544](https://github.com/guirossibrum/VariaxWorkbench/issues/544) |
| Reconnect | **missing** [#542](https://github.com/guirossibrum/VariaxWorkbench/issues/542) | **missing** [#542](https://github.com/guirossibrum/VariaxWorkbench/issues/542) | **missing** [#542](https://github.com/guirossibrum/VariaxWorkbench/issues/542) |
| Device CLI identity | **offline only** [#628](https://github.com/guirossibrum/VariaxWorkbench/issues/628) | **missing** [#542](https://github.com/guirossibrum/VariaxWorkbench/issues/542) | **missing** [#542](https://github.com/guirossibrum/VariaxWorkbench/issues/542) |

## POD HD500X

| Function | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Connect and identify | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) |
| Current read | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) |
| Library backup | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) |
| Live editing | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) |
| Write to device | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) |
| Sync | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) |
| Rig Check | **missing** HD500X device steps, **NEW** | **missing** HD500X device steps, **NEW** | **missing** HD500X device steps, **NEW** |
| Device Check | **missing** HD500X guided checks, **NEW** | **missing** HD500X guided checks, **NEW** | **missing** HD500X guided checks, **NEW** |
| Desktop file actions | **missing** [#477](https://github.com/guirossibrum/VariaxWorkbench/issues/477) | **missing** [#477](https://github.com/guirossibrum/VariaxWorkbench/issues/477) | **missing** [#477](https://github.com/guirossibrum/VariaxWorkbench/issues/477) |
| CLI file actions | **offline only** [#346](https://github.com/guirossibrum/VariaxWorkbench/issues/346) | **offline only** [#346](https://github.com/guirossibrum/VariaxWorkbench/issues/346) | **offline only** [#346](https://github.com/guirossibrum/VariaxWorkbench/issues/346) |
| Reconnect | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) |
| Device CLI | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) | **missing** [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) |

## Workbench HD and Tyler Variax

| Function | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Connect and identify | **missing** guitar identity, passive interface info available, [#578](https://github.com/guirossibrum/VariaxWorkbench/issues/578) | **missing** guitar identity, passive interface info available, [#578](https://github.com/guirossibrum/VariaxWorkbench/issues/578) | **missing** guitar identity, passive interface info available, [#578](https://github.com/guirossibrum/VariaxWorkbench/issues/578) |
| Current read | **missing** native route, [#560](https://github.com/guirossibrum/VariaxWorkbench/issues/560) | **missing** native route, [#560](https://github.com/guirossibrum/VariaxWorkbench/issues/560) | **missing** native route, [#560](https://github.com/guirossibrum/VariaxWorkbench/issues/560) |
| Library backup | **missing** [#560](https://github.com/guirossibrum/VariaxWorkbench/issues/560) | **missing** [#560](https://github.com/guirossibrum/VariaxWorkbench/issues/560) | **missing** [#560](https://github.com/guirossibrum/VariaxWorkbench/issues/560) |
| Live editing | **missing** [#604](https://github.com/guirossibrum/VariaxWorkbench/issues/604) | **missing** [#604](https://github.com/guirossibrum/VariaxWorkbench/issues/604) | **missing** [#604](https://github.com/guirossibrum/VariaxWorkbench/issues/604) |
| Write to device | **missing** [#604](https://github.com/guirossibrum/VariaxWorkbench/issues/604) | **missing** [#604](https://github.com/guirossibrum/VariaxWorkbench/issues/604) | **missing** [#604](https://github.com/guirossibrum/VariaxWorkbench/issues/604) |
| Sync | **missing** [#604](https://github.com/guirossibrum/VariaxWorkbench/issues/604) | **missing** [#604](https://github.com/guirossibrum/VariaxWorkbench/issues/604) | **missing** [#604](https://github.com/guirossibrum/VariaxWorkbench/issues/604) |
| Rig Check | **missing** Workbench HD device steps, **NEW** | **missing** Workbench HD device steps, **NEW** | **missing** Workbench HD device steps, **NEW** |
| Device Check | **missing** guided Workbench HD checks, **NEW** | **missing** guided Workbench HD checks, **NEW** | **missing** guided Workbench HD checks, **NEW** |
| File actions | **offline only** [#527](https://github.com/guirossibrum/VariaxWorkbench/issues/527) | **offline only** [#527](https://github.com/guirossibrum/VariaxWorkbench/issues/527) | **offline only** [#527](https://github.com/guirossibrum/VariaxWorkbench/issues/527) |
| Reconnect | **missing** [#505](https://github.com/guirossibrum/VariaxWorkbench/issues/505) | **missing** [#505](https://github.com/guirossibrum/VariaxWorkbench/issues/505) | **missing** [#505](https://github.com/guirossibrum/VariaxWorkbench/issues/505) |
| CLI | **offline only** file actions, [#527](https://github.com/guirossibrum/VariaxWorkbench/issues/527) | **offline only** file actions, [#527](https://github.com/guirossibrum/VariaxWorkbench/issues/527) | **offline only** file actions when built from source, [#527](https://github.com/guirossibrum/VariaxWorkbench/issues/527) |
| Device CLI | **missing** native guitar identity, [#578](https://github.com/guirossibrum/VariaxWorkbench/issues/578) | **missing** native guitar identity, [#578](https://github.com/guirossibrum/VariaxWorkbench/issues/578) | **missing** native guitar identity, [#578](https://github.com/guirossibrum/VariaxWorkbench/issues/578) |

## POD X3

| Function | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Connect and identify | **missing** [#509](https://github.com/guirossibrum/VariaxWorkbench/issues/509) | **missing** [#509](https://github.com/guirossibrum/VariaxWorkbench/issues/509) | **missing** [#509](https://github.com/guirossibrum/VariaxWorkbench/issues/509) |
| Current read | **missing** [#509](https://github.com/guirossibrum/VariaxWorkbench/issues/509) | **missing** [#509](https://github.com/guirossibrum/VariaxWorkbench/issues/509) | **missing** [#509](https://github.com/guirossibrum/VariaxWorkbench/issues/509) |
| Library backup | **missing** [#479](https://github.com/guirossibrum/VariaxWorkbench/issues/479) | **missing** [#479](https://github.com/guirossibrum/VariaxWorkbench/issues/479) | **missing** [#479](https://github.com/guirossibrum/VariaxWorkbench/issues/479) |
| Live editing | **missing** [#479](https://github.com/guirossibrum/VariaxWorkbench/issues/479) | **missing** [#479](https://github.com/guirossibrum/VariaxWorkbench/issues/479) | **missing** [#479](https://github.com/guirossibrum/VariaxWorkbench/issues/479) |
| Write to device | **missing** [#509](https://github.com/guirossibrum/VariaxWorkbench/issues/509) | **missing** [#509](https://github.com/guirossibrum/VariaxWorkbench/issues/509) | **missing** [#509](https://github.com/guirossibrum/VariaxWorkbench/issues/509) |
| Sync | **missing** [#479](https://github.com/guirossibrum/VariaxWorkbench/issues/479) | **missing** [#479](https://github.com/guirossibrum/VariaxWorkbench/issues/479) | **missing** [#479](https://github.com/guirossibrum/VariaxWorkbench/issues/479) |
| Rig Check | **missing** X3 device steps, **NEW** | **missing** X3 device steps, **NEW** | **missing** X3 device steps, **NEW** |
| Device Check | **missing** X3 guided checks, **NEW** | **missing** X3 guided checks, **NEW** | **missing** X3 guided checks, **NEW** |
| File actions | **missing** [#574](https://github.com/guirossibrum/VariaxWorkbench/issues/574) | **missing** [#574](https://github.com/guirossibrum/VariaxWorkbench/issues/574) | **missing** [#574](https://github.com/guirossibrum/VariaxWorkbench/issues/574) |
| Reconnect | **missing** [#509](https://github.com/guirossibrum/VariaxWorkbench/issues/509) | **missing** [#509](https://github.com/guirossibrum/VariaxWorkbench/issues/509) | **missing** [#509](https://github.com/guirossibrum/VariaxWorkbench/issues/509) |
| Device CLI | **missing** [#479](https://github.com/guirossibrum/VariaxWorkbench/issues/479) | **missing** [#479](https://github.com/guirossibrum/VariaxWorkbench/issues/479) | **missing** [#479](https://github.com/guirossibrum/VariaxWorkbench/issues/479) |

## Audio and recording

| Function | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Capture and save from WAV or synthetic input | **offline only** [#98](https://github.com/guirossibrum/VariaxWorkbench/issues/98) | **offline only** [#98](https://github.com/guirossibrum/VariaxWorkbench/issues/98) | **offline only** [#98](https://github.com/guirossibrum/VariaxWorkbench/issues/98) |
| Inspect native route and formats | **offline only** static PODxt route and fake ALSA results, [#118](https://github.com/guirossibrum/VariaxWorkbench/issues/118) | **offline only** fake USB packets, [#98](https://github.com/guirossibrum/VariaxWorkbench/issues/98) | **offline only** fake WASAPI input, [#98](https://github.com/guirossibrum/VariaxWorkbench/issues/98) |
| Open native capture or playback stream | **switch closed** [`AUDIO_STREAMS_APPROVED`](../switch-state.md) | **switch closed** [`AUDIO_STREAMS_APPROVED`](../switch-state.md) | **switch closed** [`AUDIO_STREAMS_APPROVED`](../switch-state.md) |
| Native capture backend | **missing** [#98](https://github.com/guirossibrum/VariaxWorkbench/issues/98) | **missing** [#302](https://github.com/guirossibrum/VariaxWorkbench/issues/302) | **missing** [#98](https://github.com/guirossibrum/VariaxWorkbench/issues/98) |
| Native playback and monitoring | **missing** [#98](https://github.com/guirossibrum/VariaxWorkbench/issues/98) | **missing** [#98](https://github.com/guirossibrum/VariaxWorkbench/issues/98) | **missing** [#98](https://github.com/guirossibrum/VariaxWorkbench/issues/98) |
| Rig Check audio steps | **switch closed** [`APPROVED_STEP_8_2`](../switch-state.md), [`APPROVED_STEP_8_3`](../switch-state.md), [`APPROVED_STEP_8_4`](../switch-state.md), [`APPROVED_STEP_8_5`](../switch-state.md) | **switch closed** [`APPROVED_STEP_8_2`](../switch-state.md), [`APPROVED_STEP_8_3`](../switch-state.md), [`APPROVED_STEP_8_4`](../switch-state.md), [`APPROVED_STEP_8_5`](../switch-state.md) | **switch closed** [`APPROVED_STEP_8_2`](../switch-state.md), [`APPROVED_STEP_8_3`](../switch-state.md), [`APPROVED_STEP_8_4`](../switch-state.md), [`APPROVED_STEP_8_5`](../switch-state.md) |
| Recording CLI | **offline only** software sources, [#98](https://github.com/guirossibrum/VariaxWorkbench/issues/98) | **offline only** software sources, [#98](https://github.com/guirossibrum/VariaxWorkbench/issues/98) | **offline only** software sources, [#98](https://github.com/guirossibrum/VariaxWorkbench/issues/98) |

## Packaging and installation

Shared desktop actions apply wherever the corresponding editor exists. The Windows ZIP contains the GUI and Rig Check. Windows Workbench CLI cells elsewhere on this page refer to source builds.

| Function | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Build and package | **offline only** Linux archive, [#619](https://github.com/guirossibrum/VariaxWorkbench/issues/619) | **offline only** universal DMG, [#273](https://github.com/guirossibrum/VariaxWorkbench/issues/273) | **offline only** ZIP, [#209](https://github.com/guirossibrum/VariaxWorkbench/issues/209) |
| Native install and launch acceptance | **offline only** X11 launcher checks, [#619](https://github.com/guirossibrum/VariaxWorkbench/issues/619) | **offline only** DMG checks, native validation pending, [#273](https://github.com/guirossibrum/VariaxWorkbench/issues/273) | **missing** GNU ZIP smoke pending, [#209](https://github.com/guirossibrum/VariaxWorkbench/issues/209) |
| Native dialogs | **offline only** fake picker, [#584](https://github.com/guirossibrum/VariaxWorkbench/issues/584) | **offline only** fake picker, [#633](https://github.com/guirossibrum/VariaxWorkbench/issues/633) | **offline only** fake picker, [#633](https://github.com/guirossibrum/VariaxWorkbench/issues/633) |
| Session log export | **offline only** [#320](https://github.com/guirossibrum/VariaxWorkbench/issues/320) | **offline only** [#320](https://github.com/guirossibrum/VariaxWorkbench/issues/320) | **offline only** [#320](https://github.com/guirossibrum/VariaxWorkbench/issues/320) |
| Workbench CLI package | **offline only** [#619](https://github.com/guirossibrum/VariaxWorkbench/issues/619) | **offline only** [#273](https://github.com/guirossibrum/VariaxWorkbench/issues/273) | **missing** CLI absent from ZIP, **NEW** |
| Native offline suite | **offline only** [#619](https://github.com/guirossibrum/VariaxWorkbench/issues/619) | **missing** [#640](https://github.com/guirossibrum/VariaxWorkbench/issues/640) | **missing** [#640](https://github.com/guirossibrum/VariaxWorkbench/issues/640) |

## Keeping this page current

Every PR that changes a cell updates it here. Link evidence for the platform, route and action. Link each gap issue and add it to the board.
