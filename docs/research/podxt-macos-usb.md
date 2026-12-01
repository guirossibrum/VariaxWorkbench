# PODxt Live USB on macOS

Local owner delivery's macOS USB image includes Workbench and Rig Check with
the shared PODxt Live USB transport. Both use the same family sessions and
gates. The ordinary offline package omits live USB. See the [macOS package
guide](../guides/macos-package.md) and [generated switch state](../switch-state.md).
Direct USB was merged in [d2a2229](https://github.com/guirossibrum/VariaxWorkbench/commit/d2a22293fa11be764aa4b0bab52abbc46a9d8ec4)
for [#274](https://github.com/guirossibrum/VariaxWorkbench/issues/274).
Automatic recovery follows [#445](https://github.com/guirossibrum/VariaxWorkbench/issues/445).

## Direct connection when configured

1. Acquire the rig lock for the gated operation and revalidate the exact
   attachment. Keep the lock through claims, checked release and reopens.
2. Verify active configuration 1 and the active interface's descriptors,
   alternate setting and interrupt endpoints. Interface 0 uses
   `usb::macos::PODXT_MIDI`. Interface 1 uses
   `usb::VARIAX_VIA_PODXT_LIVE`.
3. Use the ordinary non-seizing open and claim. A visible user client,
   including Chrome, is advisory. An OS busy or exclusive-access refusal,
   a verified conflicting binding or another access failure stops the
   relevant path. The normal claim leaves the driver, device and active
   configuration in place.
4. Use a separate handle for each interface. Check `finish()` and drop
   the handle before opening the next one. Stop on failed cleanup. A
   re-enumeration needs fresh attachment proof.
5. Workbench initial detection verifies the PODxt Live through interface 0
   and finishes it before asking for the guitar through interface 1. Refresh
   guitar uses the remembered attachment and asks only the guitar. Device
   Check selects its attachment at step 1 and reopens that pair for each
   consented operation. The shared identity policies govern retries,
   ambiguity and firmware notices. A silent Variax relay keeps the guitar
   editor offline.

Workbench, Device Check and Rig Check share attachment admission. Editors
reopen with `UsbInterfaceLink::open_attachment_borrowed` using the verified
pair and existing rig lock. [Mac attachment scan](../../crates/line6-devices/src/transport/usb/macos.rs) ·
[USB opener](../../crates/line6-devices/src/transport/usb.rs) ·
[Workbench identity](../../src/app/detection/identity.rs) ·
[Rig Check direct port](../../src/rig_check/port.rs).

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

## Discovery and attachment identity

Both apps use passive IOKit inventory for PODxt Live (`0e41:4650`) on
direct and populated hub paths, including devices without an active
configuration or interface children. Workbench shows the detected device
before identity verification. Rig Check reports inventory separately from
access. The [scan readiness design](../design/macos-podxt-usb-readiness.md)
covers descriptor failures and passive retry.

Correlate the selected registry service with the libusb route and address
under the rig lock. Workbench retains the route and address in
`DeviceKey.attachment.usb_location()`. A run without a verified tab key
requires one exact result from `usb::macos::attachments()`. Reject stale
or ambiguous matches before opening. Removal, replacement, wake or
inconsistent metadata invalidates prior proof. An unrelated neighbor
change can leave the selected attachment usable.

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
for native hardware verification.
[Vendored bus and parent assignment](https://github.com/guirossibrum/VariaxWorkbench/blob/f0d255e0111191bb499c6635644653e76703de14/third_party/usb/libusb1-sys-0.7.0/libusb/libusb/os/darwin_usb.c#L1327-L1350) ·
[Vendored port-chain construction](https://github.com/guirossibrum/VariaxWorkbench/blob/f0d255e0111191bb499c6635644653e76703de14/third_party/usb/libusb1-sys-0.7.0/libusb/libusb/core.c#L948-L968)

## Diagnostics

Workbench renders the ASCII pending-card text `PODxt Live detected. Preparing its USB connection.` during eligible recovery.

| Observed outcome | Presentation or design requirement |
| --- | --- |
| Device service found, active configuration or interfaces unavailable | “PODxt Live detected. Preparing its USB connection.” for an eligible attachment. |
| Visible non-conflicting client with successful open and required claims | Continue normally. Client presence is optional local diagnostic detail. |
| Cooperative rig lock busy | “Another rig operation is in progress.” Defer or allow retry when it finishes. |
| Actual exclusive-access refusal during device open or interface claim | “macOS reports the PODxt Live is already in use” with the affected stage or interface. Ask the user to release the conflicting access if known. |
| Verified conflicting binding or other access denial | Name the verified binding where available or report the specific denied stage. |
| Attachment lost or changed | “The USB connection changed. Check again.” Keep the offline tab and inventory refresh available. |
| Activation refused or accepted with missing interfaces | The Workbench card says “Couldn't activate the PODxt Live's USB connection on this Mac. Replug it and try again.” The log distinguishes the native outcome from publication. |
| Identity is unverified | Give reported and tested versions, with offline editing available. |

Record the failed phase, whether configuration evidence was cached or
fresh, whether the selected attachment still matched, the native result,
affected interface, if any, and acceptance and publication as separate
observations. Keep raw registry identifiers and client details local.
Exported summaries need no other peripheral or process details.

## Verification before release

Offline recovery tests use fake registry and device adapters. The
[macOS USB parity card](../test-cards/podxt-macos-usb-test-card.md) covers native
acceptance. Verify Mach-O slices and deployment separately from hardware
results on Apple silicon and supported Intel/Catalina.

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
