# Shared PODxt Live connection on macOS

Design for [#274](https://github.com/guirossibrum/VariaxWorkbench/issues/274),
reviewed against production commit `a420df4`. Direct macOS PODxt Live USB
support for Workbench and Rig Check was merged in
[d2a2229](https://github.com/guirossibrum/VariaxWorkbench/commit/d2a22293fa11be764aa4b0bab52abbc46a9d8ec4).
Automatic recovery follows the [owner decision in #445](https://github.com/guirossibrum/VariaxWorkbench/issues/445). Native power-cycle acceptance remains with the owner. The scope includes the
[design checkpoint](https://github.com/guirossibrum/VariaxWorkbench/issues/274#issuecomment-7193813576),
[non-conflicting clients](https://github.com/guirossibrum/VariaxWorkbench/issues/274#issuecomment-7193850150),
and [populated hubs](https://github.com/guirossibrum/VariaxWorkbench/issues/274#issuecomment-7193877940).

## Evidence and its limits

Rig Check previously listed the PODxt Live in inventory and failed at active
configuration descriptor validation before sending MIDI. The owner reports
that the first activation preflight refused on a foreign IOKit user-client
entry. After Chrome quit, a saved registry snapshot still showed the matched
device with an advertised configuration and no interface children. The
subsequent approved Gatekeeper run confirmed the same attachment, read active
configuration 0, and issued one macOS configuration-1 activation. macOS
accepted it and published interfaces 0 and 1. The run ended without an
interface claim or MIDI.

The earlier preflight refusal records client presence. An OS exclusive-open
refusal was never established in that run. The sequence leaves the cause of
configuration 0 open. The successful activation establishes interface
publication for that attachment on that run. Reopen, firmware identity,
persistence across sleep or reconnect, Intel runtime, and application parity
remain to be verified. The raw evidence stays private.

## Discovery and attachment identity

Give both apps a shared macOS inventory sourced from IOKit device services.
Select PODxt Live by VID/PID `0e41:4650` at device level, independent of its
configuration, published interfaces, descriptor access, or ability to open.
Workbench shows a detected-device card even when live actions are unavailable.
Rig Check inventory reports the same detected device and leaves the actual
access outcome to the connection step. Enumerate direct ports and every
populated hub branch. Filter unrelated peripherals out before evaluating
configuration, ownership or access. The discovery adapter should require
registry metadata only. The current libusb scanner filters entries it could
cache and may fetch a device descriptor to populate that cache, so its results
alone cannot satisfy the inventory requirement.

Correlate the chosen IOKit service with the libusb device by exact VID/PID,
full location ID and bus/port chain, enumeration address, and service entry
ID or equivalent backend session identity tied to that service. Expose the
correlation through the shared Mac transport. The existing portable
`path,address` pair alone cannot rule out an address reused after a quick
replug. Treat missing correlation and ambiguous results as detected but
unavailable for opening. When no attachment has been selected, require a
single exact candidate under the lock or an explicit selection. When there is
a selection, reject changes and never substitute a neighbor, another PODxt,
or a later attachment at the old address. Invalidate live tokens and pending
results on target removal, replacement, wake, or inconsistent metadata.
Unrelated neighbor changes leave a still-matching token usable.

Current source: [Mac attachment scan](../crates/line6-devices/src/transport/usb/macos.rs),
[Darwin device descriptor cache and scan](../third_party/usb/libusb1-sys-0.7.0/libusb/libusb/os/darwin_usb.c#L1072),
[Workbench attachment reconciliation](../src/app/detection/mod.rs),
[Rig Check inventory and direct port](../src/rig_check/port.rs).

### Passive route parity

The pinned Darwin backend uses the USB registry plane to find each parent with
a `sessionID`. Its adjacent comment names the Service plane, but the call
passes `kIOUSBPlane` (`IOUSB`). The separate `get_device_port` function uses
`PortNum` first and consults the immediate Service-plane parent's `port` data
as a fallback. Passive inventory follows those same two lookups. The planes
can expose different ancestry, as Apple's device path example shows.
[Vendored parent and port lookups](https://github.com/guirossibrum/VariaxWorkbench/blob/f0d255e0111191bb499c6635644653e76703de14/third_party/usb/libusb1-sys-0.7.0/libusb/libusb/os/darwin_usb.c#L1151-L1185) ·
[Apple's registry plane example](https://developer.apple.com/library/archive/documentation/DeviceDrivers/Conceptual/AccessingHardware/AH_IOKitLib_API/AH_IOKitLib_API.html)

The backend takes the bus from the top byte of `locationID` and emits the
nonzero port chain from root to leaf. With complete topology, the direct
fixture uses bus 1 and leaf port 2 (`1-2`), and the populated-hub fixture uses
bus 1, hub port 4 and leaf port 3 (`1-4.3`). A neighbor contributes no port to
the selected device's ancestry. If a leaf port or known intermediate hop is missing, the
device remains listed and the passive record supplies no candidate. A
candidate must still pass the existing exact libusb selection and open checks.
The fixtures cover route formatting and candidate selection from observed
metadata. They leave real registry-to-libusb parity on both Mac architectures
for native owner verification.
[Vendored bus and parent assignment](https://github.com/guirossibrum/VariaxWorkbench/blob/f0d255e0111191bb499c6635644653e76703de14/third_party/usb/libusb1-sys-0.7.0/libusb/libusb/os/darwin_usb.c#L1327-L1350) ·
[Vendored port-chain construction](https://github.com/guirossibrum/VariaxWorkbench/blob/f0d255e0111191bb499c6635644653e76703de14/third_party/usb/libusb1-sys-0.7.0/libusb/libusb/core.c#L948-L968)

## Direct connection when configured

1. Run each action through its existing operation gate. Obtain the existing
   rig lock before opening and keep it through the operation, interface
   transitions and cleanup. Revalidate the selected attachment against
   fresh metadata under the lock before every open or reopen.
2. Verify active configuration 1 and the published interfaces required by
   the requested operation. Keep the descriptor, alternate-setting and
   interrupt-endpoint checks (interface 0 for PODxt MIDI and interface 1 for
   the Variax relay). An indexed descriptor establishes what the device
   advertises. A safe claim requires an active configuration and the matching
   live interface. A missing active descriptor is an unknown active state
   until independently verified.
3. Use the ordinary non-seizing device open and interface claim. Keep driver
   protection on the required interfaces of the matched device. Browser
   processes and visible user clients are advisory observations. With no
   actual OS refusal or verified conflicting binding, the connection must
   succeed with Chrome running normally or a visible non-conflicting client.
   The current Darwin kernel-driver heuristic treats any interface child as a
   driver; distinguish a verified conflicting binding from child presence
   before using that result to refuse. Preserve native error and phase
   information. Stop for an actual exclusive-access/busy refusal or a verified
   conflicting binding. Treat other access errors according to their own codes.
   Darwin libusb can reuse an in-process device open. The rig lock and
   finish-before-reopen rule must keep that reuse from masking a refusal.
4. Open one interface at a time, explicitly finish and drop the handle
   before reopening the other under the same lock. Stop on failed cleanup.
   Verify the PODxt Live through the existing identity exchange (tested
   firmware 3.01). Verify the Variax through the existing relay identity
   exchange when requested (tested firmware 3.10), with only the resend already
   allowed by that procedure. Keep offline editing available and apply the
   existing firmware admission policy when identities differ. No Variax live
   tab on silence.

Share the attachment and admission logic in the device crate. Workbench calls
it from automatic identity and Device Check's staged operations. Rig Check
calls it from the existing locked direct port, preserving consent and step
order. Both use the same disposition for inventory, access refusal and
configuration unavailable. The Linux and no-USB paths retain their existing
behavior.

Current source: [Workbench identity workers](../src/app/detection/identity.rs),
[Device Check](../src/device_probe.rs), [Rig Check direct port](../src/rig_check/port.rs),
[rig lock](../crates/line6-devices/src/device_lock.rs),
[USB opener](../crates/line6-devices/src/transport/usb.rs),
[PODxt descriptor verification](../crates/line6-devices/src/transport/usb/podxt.rs),
[Darwin device open](../third_party/usb/libusb1-sys-0.7.0/libusb/libusb/os/darwin_usb.c#L1411),
[interface claim](../third_party/usb/libusb1-sys-0.7.0/libusb/libusb/os/darwin_usb.c#L1649),
[driver heuristic](../third_party/usb/libusb1-sys-0.7.0/libusb/libusb/os/darwin_usb.c#L2045),
[error mapping](../third_party/usb/libusb1-sys-0.7.0/libusb/libusb/os/darwin_usb.c#L328).

## Recovery when unconfigured

Workbench attempts recovery automatically in its initial identity worker at
startup and hot-plug. Device Check, Rig Check and CLI live connections use the
same locked preparation. Passive scans only read registry metadata.

1. Hold the existing rig lock and correlate the exact PODxt Live service by
   registry ID, location and address, and the existing libusb port route.
   Verify the indexed configuration-1 descriptor and both MIDI interface
   profiles. When both interfaces are absent and the active registry value is
   absent or 0, check for conflicting services and use ordinary USBDeviceOpen.
   IOKit user-client entries alone are advisory.
2. Send one bounded device-recipient GET_CONFIGURATION. Require exactly one
   byte. Fresh 0 requires a second matching registry observation and absent
   interfaces. Fresh 1 closes the maintenance handle and advances to active
   validation without a configuration write. Other results stop the attempt.
3. Reserve the write attempt under the rig lock using the Mac boot session
   and registry generation. Workbench, Rig Check and the CLI share the
   reservation across processes, including when the native outcome is
   uncertain. Recheck the exact service and call
   `IOUSBDeviceInterface650::SetConfigurationV2(1, true, false)` once, with
   interface matching enabled and remote wakeup disabled. The maintenance
   operation uses only a non-seizing device handle and the two configuration
   requests. A replug provides a new attachment for another attempt.
4. Check the maintenance handle close. Observe the registry at most six
   times, 200 ms apart, for configuration 1 and both interfaces on the same
   service. The session log records the device read, configuration acceptance
   and interface publication as separate events. The host's accepted
   configuration remains in place.
5. Refresh the pinned Darwin libusb active-config cache on that service by
   confirming the registry configuration and the two interfaces in IOKit's
   native device view. Verify configuration 1 before handing off to the
   ordinary descriptor checks, claims and gated identity exchange.

Apple SDK reference is `IOKit/usb/IOUSBLib.h` for
`IOUSBDeviceInterface650`. The historical owner run provides
[sanitized activation evidence](https://github.com/guirossibrum/VariaxWorkbench/issues/274#issuecomment-7193758024).

## Diagnostics

| Observed outcome | Proposed presentation |
| --- | --- |
| Device service found, active configuration or interfaces unavailable | “PODxt Live detected. Preparing its USB connection.” for an eligible attachment. |
| Visible non-conflicting client with successful open and required claims | Continue normally. Client presence is optional local diagnostic detail. |
| Cooperative rig lock busy | “Another rig operation is in progress.” Defer or allow retry when it finishes. |
| Actual exclusive-access refusal during device open or interface claim | “macOS reports the PODxt Live is already in use” with the affected stage or interface. Ask the user to release the conflicting access if known. |
| Verified conflicting binding or other access denial | Name the verified binding where available or report the specific denied stage. |
| Attachment lost or changed | “The USB connection changed. Check again.” Keep the offline tab and inventory refresh available. |
| Activation refused or accepted with missing interfaces | The Workbench card says “Couldn’t activate the PODxt Live’s USB connection on this Mac. Replug it and try again.” The log distinguishes the native outcome from publication. |
| Identity is unverified | Give reported and tested versions, with offline editing available. |

Record the failed phase, whether configuration evidence was cached or
fresh, whether the selected attachment still matched, the native result,
affected interface, if any, and acceptance and publication as separate
observations. Keep raw registry identifiers and client details local.
Exported summaries need no other peripheral or process details.

## Verification before release

Offline recovery tests use fake registry and device adapters. The owner runs the physical checks. Run the eventually approved acceptance cases in both apps
on Apple silicon and on the supported Intel/Catalina target. Verify actual
Mach-O slices and deployment before runtime verification.

| Scenario | Required result |
| --- | --- |
| Direct port and populated hub, including an unconfigured or busy PODxt | Both apps list the OS-enumerated PODxt. Inventory performs no interface claim. Access is reported separately. |
| Neighbor disconnect or address change on the hub, with another client active | The selected PODxt stays selected if unchanged. The neighbor is never opened or reported as PODxt contention. |
| Configured PODxt with Chrome running normally or a visible non-conflicting client on the PODxt | Non-seizing open and required interface claims succeed, with normal identity and zero configuration writes. No per-Mac Terminal step. |
| Automatic recovery with Chrome running normally or a visible non-conflicting client on the PODxt | Fresh 0 allows one activation, then verified publication and normal reopen. |
| Actual PODxt device-open refusal, interface-claim refusal, or verified binding | Report the exact phase and keep detection. Stop without seizing, detaching or attempting recovery on a known conflict. |
| Cooperative lock, synthetic timeout and failed cleanup | No overlap between apps or interface handles. Timeout/refusal closes the attempt; cleanup failure stops reopening. |
| Fresh 0, fresh 1, invalid or contradictory evidence, unsupported API | Only the fully verified fresh-0 case calls the host API, once. Refusal, partial publication and stale libusb cache cannot advance to a claim. |
| Unplug/replug, address reuse, or sleep/wake with configuration retained or lost | Invalidate stale results and revalidate the exact attachment. Retained configuration uses direct connect. A newly enumerated unconfigured attachment enters automatic recovery. |
| PODxt 3.01 and Variax 3.10, differing reported firmware, or a silent guitar | Existing identity gates and version notices hold. A quiet relay never yields a connected guitar tab. |

In fake coverage assert exact selection, call order, operation gate and
lock lifetime, zero writes on direct/refused paths, one write on the
eligible path, and configured verification before claim. On native runs
record whether each device or interface open was actually refused and what
ownership was observed. A visible client or browser process alone records
neither success nor contention.
