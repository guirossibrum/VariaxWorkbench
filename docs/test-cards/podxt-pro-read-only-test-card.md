# PODxt Pro read-only attachment card (pending)

This card tracks the rackmount PODxt Pro in [#487](https://github.com/guirossibrum/VariaxWorkbench/issues/487). **Hardware result: pending.** No agent has run it. The [project safety disclaimer](../../README.md#safety) applies. Workbench does not currently admit a native Pro attachment, and this card does not authorize a device message or change that admission.

## Scope and starting state

Use only a PODxt Pro, not a desktop PODxt or PODxt Live. Record the model written on the unit, host OS and version, physical connection, and the USB information the operating system already displays. Close any application that could send MIDI. Leave the device in its normal playing state. Record any uncertainty instead of changing a setting. This card reads no preset, performs no store, backup, restoration, firmware update, reset, or audio test.

The [Windows driver inventory](../research/driver-windows-podxt.md) declares vendor `0e41`, product `5050` for the Pro; [macOS driver declarations](../research/driver-macos-podxt.md) name configuration 1 and interface 0. These are static source facts, not a captured descriptor or proof of a usable route. The independently parsed owner-supplied `PODxtPro_3_02.xtf` declares product `00030005` and version 3.02; it does not establish the version installed on this unit ([inventory](../reference/line6-editor-map.md#podxt-family-and-the-rest-of-line-6-edit-306)).

## Read-only observations

1. In the operating system's existing device information view, record whether it lists vendor `0e41` and product `5050`. Record observed configuration and interface details only if the view already provides them. Do not select a configuration, alternate setting, driver, port, or endpoint.
2. Record whether the same USB entry disappears and returns during any ordinary disconnect and reconnect that has already occurred. If this was not observed, mark it **not tested**; do not disconnect solely to complete this card.
3. Workbench identity, installed firmware and checked release are **not tested**. A future identity inquiry needs a separately evidenced connection, message path and release procedure before this card can specify it. Do not infer those from PODxt Live or the synthetic socket fixture.
4. Stop if the OS shows a different USB product, a device error, or the view would require opening a device, sending MIDI, changing a driver or setting, or enabling a route. Record what was observed and leave the remaining fields pending.

## Report

Record date, model label, OS, connection, observed USB IDs and any displayed configuration/interface fields, whether disconnect/reconnect was already observed, and any errors or missing fields. Mark identity exchange, firmware, endpoint pairing and checked release **pending**. Omit serial numbers, user presets, captures and private paths from public reports. A matching USB ID is a passive identification observation, not proof of route safety or product support.
