# Session log diagnostic coverage

[#387](https://github.com/guirossibrum/VariaxWorkbench/issues/387) asks
whether one session log can explain what the owner saw and did, what the
device exchanges established, and why an operation waited, failed, or
recovered. The detailed [producer and action inventory](session-log.md#coverage)
lists the entry points, records and offline fixtures for each surface.

## Coverage matrix

| Surface and records | Diagnosis available | Evidence still needed |
| --- | --- | --- |
| Shell and shared controls `ui` | Typed command, input and outcome. Operation and parent IDs correlate a click with dispatch, confirmation and affected tabs. | A background state can change without a click. The rendered connection card now has its own record. Other rendered surfaces have their existing action and result evidence. [Shell inventory](session-log.md#workbench-shell-action-inventory) |
| Connection cards `connection_card` | The status branch actually painted for a logical card and generation, optional upstream card, and counts for visible sync progress. The same status produces one record across repaints. An update replaced before rendering produces zero records. | The shell can bind the read operation with `Connections::observe_sync_status`. Before binding, the card uses its own Workbench operation. Detail strings stay private. The sync attempt supplies the typed cause. [#384](https://github.com/guirossibrum/VariaxWorkbench/issues/384) |
| Discovery and scheduling `connection`, `route_use`, `timed_check` | Existing route class, verification, detach, retry delay and publication. New records can identify the actual contention resource and holder operation, wait duration, timed purpose and result, interruption cause, and which earlier attempt a verified recovery resolved. | Production emitters and correlation for paired Follow, timed check, sweep and the startup card admission. [#384](https://github.com/guirossibrum/VariaxWorkbench/issues/384) |
| Shared protocol and native routes `transport`, `checked_release` | Closed request, reply, route and native boundary types, sequence, outcome, and duration where available. Orphan-quiet now explicitly identifies an unattributed fragment and retains the active wait's request context when known. Checked release and quarantine retain terminal evidence. | A lone tail cannot establish the sender or prior request. Correlate a prior operation only where the receive owner can prove it. The route class alone cannot identify concurrent holders. [Transport inventory](session-log.md#lane-1-detection-and-shared-transport-audit-333) |
| Variax editor and family `ui`, `connection`, `transport.variax` | Typed editor actions and exchange reasons, including identity, span retries, sweep, read-back, preset return, Follow and protocol cleanup. Acquisition and reuse are correlated to checked results. | Some family failures have a low-level reason but no typed user-facing terminal outcome. Preserve the family reason and add the scheduling decision on the attempt. [Variax inventory](session-log.md#variax-editor-audit-lane-3-333) |
| PODxt editor and family `ui`, `podxt_sync`, `podxt_store`, `transport.podxt`, `operation_finished` | Typed recall intent and target, cached or addressed evidence, draft retention, verification, store outcome, and checked release. | Native switch drain, settle and verification waits require named boundaries with outcome and duration. A poll alone cannot explain which wait produced it. [#386](https://github.com/guirossibrum/VariaxWorkbench/issues/386) · [PODxt inventory](session-log.md#lane-4-podxt-coverage-audit-333) |
| HD500X and Recording `ui`, operation outcomes | Closed offline editor and file actions, and recording-control intent. Each surface exposes its available actions through the shared inventory. | HD500X live device support and recording streams lack production workflows. Offline result flags describe local behavior. [HD500X inventory](session-log.md#hd500x-offline-editor-action-inventory) |
| Device Check `ui`, `device_check_stage`, `device_check_aux`, `transport` | Consent, stage and worker admission, picker disposition, results and scoped device exchanges. | A stopped stage alone can conflate refusal and failure. The deeper producer records carry reasons where available. [Device Check inventory](session-log.md#normal-device-check-action-inventory) |
| Rig Check `rig_check`, `transport` | Launch mode, catalogue ID, stage and decision, typed stop or failure classification, recovery, cleanup, and report actions. | The private report carries exact answers and display details. Standalone owner probes use private capture formats. [Rig Check inventory](session-log.md#rig-check-session-log) |
| Session lifecycle `session_started`, `session_finished`, `queue_overflow`, `size_limit`, `gui_startup_failed` | Log availability and termination evidence, dropped counts by level, file cap, and startup failure. | A full queue or file limits reconstruction. The session ID and drop records define the scope of any diagnosis. [Log retention and privacy](session-log.md) |

Build 691 contained 7,802 records, including 16 orphan-quiet observations
split equally across transport waits and Variax family summaries. Those layers
can describe the same exchange. Both ERROR records were Variax family
observations. Their enclosed reasons represented identity cancellation and
a preflight read failure. The later publication cancellation had no typed
cause. The connection and transport timeline could show when a worker
opened a link or yielded. It could only suggest which owner blocked it.
The PODxt switch polls gave timing with no phase label. Connection-card
status required separate visual evidence. These are aggregate observations
from the private run.

## Severity policy

| Level | Producer decision |
| --- | --- |
| TRACE | An individual UI gesture, routine transport exchange, or detailed protocol fact. |
| DEBUG | A normal internal decision, expected cancellation, or a fine-grained state change such as a visible progress count. |
| INFO | A meaningful milestone, operator decision, visible card transition, ownership handoff, retry schedule, or verified recovery. |
| WARN | An abnormal attempt or degraded observation that leaves room for retry, checked cleanup, or recovery. This includes timeouts, transport primitives returning failure, and scheduler interruptions. |
| ERROR | A user-affecting operation has ended unsuccessfully or an explicit stop leaves device or recovery state unverified. Diagnostic log loss also uses ERROR so public logs report missing evidence. |
| CRITICAL | A fatal application problem prevents the session from operating, such as GUI startup failure. |

The workflow owner emits a terminal failure with a closed reason after its
existing retry, handoff and cleanup decisions. An interrupted attempt records
its reason and the causal operation when known. Its verified recovery uses a
new or resumed operation and a `caused_by` link to the interrupted attempt
in the same session. A verified result for some other request proves only
that request succeeded. For paired startup, readiness and waiting are
separate from user-affecting failure. [#384](https://github.com/guirossibrum/VariaxWorkbench/issues/384)
owns the ordering and suppression of premature failure on the card.

Keep the owner TRACE and public ERROR thresholds. Record only enums, numeric
counts, elapsed times and process-local references approved by the schema.
Names, paths, serials, hardware addresses, raw packets, and free-form
display or error strings stay outside the log.

## Integration points

- **#384**. Bind the admitted sync card to its operation with
  `Connections::observe_sync_status`. At the scheduling boundary write
  `route_use` when ownership is contested, acquired, yielded or released.
  Name the observed holder, if available, and record elapsed wait and a
  refusal reason when admission fails. Use `timed_check` for both the check
  purpose and its verified, unverified, skipped or cancelled outcome.
  Use `connection_caused_by` with `Interrupted` for scheduler supersession,
  `connection_recovered` when that interrupted work is verified, and
  `connection_reason` with `Failed` for a terminal decision. Exercise
  overlapping work with fake workers and assert both visible card and log order.
- **#386**. Preserve the switch operation across the actual drain, settle
  and verification waits. Emit typed boundaries in the shared PODxt
  diagnostics and serialize them under the existing transport vocabulary,
  with measured duration and outcome. Assert the phase order against the
  fake switch transcript and keep its sends and wait behavior intact.
