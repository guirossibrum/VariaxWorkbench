"""Run the POD X3 opcode dispatcher in Unicorn and record queued replies.

Bean 2.00 and live 2.01 are executed. Optional --pro only checks that the
bean dispatcher sequences are absent from the Pro image, and does not
start Unicorn on that image. The file image is big-endian words. Unicorn
sees those words reversed into little-endian ARM memory. SRAM bodies are
absent: the send trampoline is captured, and every other SRAM entry returns
to its caller. Nothing here is a device run. Captured sends and device
writes are published as length and SHA-256. The JSON has no image bytes.
"""

import argparse
import hashlib
import json
import struct
import sys
from pathlib import Path

from map_x3_121 import ADD_PC, BASE_PTR, EXIT_OFFSET, SETUP_POOL, TRAMPOLINES
from map_x3_container import BEAN_SHA256, LIVE_SHA256, parse_archive
from map_x3_soc import FILE_VEC, VA_BASE, be_word, exec_half, file_of, high_end

RAM_BASE = 0x40000000
RAM_SIZE = 0x100000
REQUEST = 0x400E0000
STACK = 0x400F7000
SENTINEL = 0xE1000000
INSTRUCTION_LIMIT = 250000
STUB_CAP = 64
EDIT_STATUS_SHA256 = "6fbfde020436132a74db4437753eb44562155516d3b4737916f3aed52517f9ec"
ZERO_DWORD_SHA256 = "df3f619804a92fdb4057192dc43dd748ea778adc52bc498ce80524c014b81119"
COMMAND3_BYTE_SHA256 = "4bf5122f344554c53bde2ebb8cd2b7e3d1600ad631c385a5d7cce23c7785459a"
STORED_FLAG_DWORD_SHA256 = "67abdd721024f0ff4e0b3f4c2fc13bc5bad42d0b7851d456d88d203d15aaa450"

IMAGES = ("bean_2_00", "live_2_01")
SHA = {"bean_2_00": BEAN_SHA256, "live_2_01": LIVE_SHA256}


def ramp(origin, length):
    return bytes((origin + index) & 0xFF for index in range(length))


def le32(value):
    return struct.pack("<I", value & 0xFFFFFFFF)


def word_hex(value):
    return f"0x{value & 0xFFFFFFFF:08x}"


def sha256(blob):
    return hashlib.sha256(blob).hexdigest()


def header_for(total_bytes):
    if total_bytes % 4:
        raise ValueError(f"host buffer length {total_bytes} is not a dword multiple")
    return 0x400A0000 | ((total_bytes // 4) - 1)


# Explicit synthetic fixture input, not a universal librarian counter.
FIXTURE_CHANNEL = 3
FIXTURE_PROPERTY_BYTE = 1


def host_message(opcode, arguments, payload=b"", header=None, *,
                 channel=FIXTURE_CHANNEL, property_byte=FIXTURE_PROPERTY_BYTE):
    if not (0 <= channel <= 0xff and 0 <= property_byte <= 0xff):
        raise ValueError("synthetic channel and property byte must fit in one byte")
    command = (opcode << 24) | (channel << 8) | property_byte
    body = le32(command) + b"".join(le32(item) for item in arguments) + payload
    total = 4 + len(body)
    resolved = header_for(total) if header is None else header
    return {
        "opcode": f"0x{opcode:02x}",
        "header": word_hex(resolved),
        "command": word_hex(command),
        "arguments": [word_hex(item) for item in arguments],
        "payload_length": len(payload),
        "payload_sha256": sha256(payload) if payload else None,
        "length": total,
        "host_sha256": sha256(le32(resolved) + body),
        "firmware": body,
    }


def cases():
    tone0 = ramp(0, 0x800)
    tone1 = ramp(0x80, 0x800)
    both = tone0 + tone1
    sixteen = ramp(0x10, 16)
    rows = [
        ("read-edit-buffer", "stored or current read", "#509", host_message(0x00, [0xFFFFFFFF])),
        ("read-stored-slot", "stored or current read", "#509", host_message(0x00, [1])),
        ("both-tones-edit-buffer", "both tones", "#509", host_message(0x02, [0xFFFFFFFF], both)),
        ("both-tones-stored-slot", "both tones", "#509", host_message(0x02, [1], both)),
        ("one-tone-0", "one tone", "#509", host_message(0x04, [0], tone0)),
        ("one-tone-1", "one tone", "#509", host_message(0x04, [1], tone1)),
        ("one-tone-rejected", "one tone", "#509", host_message(0x04, [2], tone0)),
        ("edit-0x12", "two values", "#509", host_message(0x12, [0, 0x11111111, 0x22222222])),
        ("edit-0x13", "boolean parameter", "#509", host_message(0x13, [0, 0x00030000, 1])),
        ("edit-0x14", "parameter sentinel", "#509", host_message(0x14, [0, 0x00010000, 0x10])),
        ("edit-0x15", "parameter full", "#509", host_message(0x15, [0, 0x00010000, 0x20, 0x30, 0x40])),
        ("edit-0x16", "parameter table", "#509", host_message(0x16, [0, 0x00010000, 0x50, 0x60])),
        ("command-3", "session command", "#509", host_message(0x20, [0, 3, 1])),
        ("query-3", "session query", "#509", host_message(0x21, [3])),
        ("slot-select", "slot select", "#509", host_message(0x27, [1])),
        ("index-0x10", "unnamed", "inferred-layout", host_message(0x10, [0], sixteen)),
        ("index-0x11", "unnamed", "inferred-layout", host_message(0x11, [0x11, 0x12, 0x13, 0x14])),
    ]
    built = []
    for name, catalog_name, source, message in rows:
        built.append({
            "name": name,
            "catalog_name": catalog_name,
            "layout_source": source,
            "message": message,
            "payload_formula": payload_formula(message),
        })
    return built, tone0, tone1


def payload_formula(message):
    if not message["payload_length"]:
        return None
    if message["payload_length"] == 16:
        return "(0x10 + offset) & 0xff"
    if message["payload_length"] == 0x800 and message["opcode"] == "0x04":
        argument = int(message["arguments"][0], 16)
        origin = 0 if argument == 0 else 0x80
        return f"({origin:#x} + offset) & 0xff"
    if message["payload_length"] == 0x1000:
        return "offset < 0x800: offset & 0xff; else (0x80 + offset - 0x800) & 0xff"
    return None


def expected_headers():
    return {
        12: 0x400A0002,
        20: 0x400A0004,
        24: 0x400A0005,
        28: 0x400A0006,
        0x80C: 0x400A0202,
        0x100C: 0x400A0402,
    }


def check_headers(rows):
    known = expected_headers()
    for row in rows:
        message = row["message"]
        if row["layout_source"] == "#509":
            pinned = known.get(message["length"])
            if pinned is None or int(message["header"], 16) != pinned:
                raise ValueError(f"{row['name']} header {message['header']} for length {message['length']}")


def cpu_image(image, file_end):
    raw = image[FILE_VEC:file_end]
    if len(raw) % 4:
        raise ValueError("high copy is not a whole number of words")
    out = bytearray(len(raw))
    for offset in range(0, len(raw), 4):
        out[offset:offset + 4] = raw[offset:offset + 4][::-1]
    return bytes(out)


def check_cpu_image(image, cpu, entry):
    for va in (entry, entry + 2, entry + 4):
        found = struct.unpack_from("<H", cpu, va - VA_BASE)[0]
        if found != exec_half(image, va):
            raise ValueError(f"execution halfword at {va:#x} did not survive the endian swap")
    pool = entry + 0x3A + 4 + EXIT_OFFSET + 0x10
    # Tone-base pool sits 0x10 past the epilogue in both images checked below.
    if struct.unpack_from("<I", cpu, pool - VA_BASE)[0] != be_word(image, pool):
        raise ValueError(f"pool word at {pool:#x} did not survive the endian swap")


class Machine:
    def __init__(self, image, label):
        from unicorn import Uc, UC_ARCH_ARM, UC_HOOK_CODE, UC_HOOK_MEM_READ, UC_HOOK_MEM_UNMAPPED, UC_HOOK_MEM_WRITE, UC_MODE_LITTLE_ENDIAN, UC_MODE_THUMB
        from unicorn.arm_const import UC_ARM_REG_LR, UC_ARM_REG_PC, UC_ARM_REG_R0, UC_ARM_REG_R1, UC_ARM_REG_R2, UC_ARM_REG_SP

        self.regs = {
            "pc": UC_ARM_REG_PC, "lr": UC_ARM_REG_LR, "sp": UC_ARM_REG_SP,
            "r0": UC_ARM_REG_R0, "r1": UC_ARM_REG_R1, "r2": UC_ARM_REG_R2,
        }
        self.label = label
        self.entry = ADD_PC[label] - 0x3A
        self.sites = TRAMPOLINES[label]
        self.send = self.sites["send_sram"] & ~1
        self.setup = SETUP_POOL[label] & ~1
        self.message = self.sites["message_sram"] & ~1
        file_end = high_end(image)
        cpu = cpu_image(image, file_end)
        check_cpu_image(image, cpu, self.entry)
        if be_word(image, self.sites["send"] + 4) != self.sites["send_sram"]:
            raise ValueError(f"{label} send pool moved")
        if be_word(image, self._setup_flash() + 4) != SETUP_POOL[label]:
            raise ValueError(f"{label} setup pool moved")
        flash_size = (len(cpu) + 0xFFF) & ~0xFFF
        self.uc = Uc(UC_ARCH_ARM, UC_MODE_THUMB | UC_MODE_LITTLE_ENDIAN)
        self.uc.mem_map(VA_BASE, flash_size)
        self.uc.mem_write(VA_BASE, cpu)
        self.uc.mem_map(RAM_BASE, RAM_SIZE)
        self.uc.mem_map(SENTINEL, 0x1000)
        # A helper that returns 0 is then used as a pointer. The zero page
        # makes that load defined. It is not device memory.
        self.uc.mem_map(0, 0x1000)
        self.state = {}
        self.uc.hook_add(UC_HOOK_CODE, self._on_flash, begin=VA_BASE, end=VA_BASE + flash_size - 1)
        self.uc.hook_add(UC_HOOK_CODE, self._on_sram, begin=RAM_BASE, end=RAM_BASE + RAM_SIZE - 1)
        self.uc.hook_add(UC_HOOK_MEM_WRITE, self._on_write, begin=RAM_BASE, end=REQUEST - 1)
        self.uc.hook_add(UC_HOOK_MEM_READ, self._on_read, begin=REQUEST, end=REQUEST + 0x1FFF)
        self.uc.hook_add(UC_HOOK_MEM_READ, self._on_null, begin=0, end=0xFFF)
        self.uc.hook_add(UC_HOOK_MEM_UNMAPPED, self._on_unmapped)

    def _setup_flash(self):
        from map_x3_121 import SETUP_AT
        return SETUP_AT[self.label]

    def _on_flash(self, _uc, _address, _size, _user):
        self.state["instructions"] += 1
        if self.state["instructions"] >= INSTRUCTION_LIMIT:
            self.state["stop"] = "instruction_limit"
            self.uc.emu_stop()

    def _on_sram(self, _uc, address, _size, _user):
        if self.state.get("pending") is None:
            self.state["pending"] = address & ~1
            self.uc.emu_stop()

    def _on_write(self, _uc, _access, address, size, _value, _user):
        self.state["writes"].append((address, size))

    def _on_read(self, _uc, _access, address, size, _value, _user):
        self.state["reads"].append((address, size))

    def _on_null(self, _uc, _access, address, size, _value, _user):
        self.state["null_reads"].append((address, size))

    def _on_unmapped(self, _uc, access, address, size, _value, _user):
        self.state["stop"] = "unmapped"
        self.state["fault"] = {"access": int(access), "address": word_hex(address), "size": size}
        return False

    def _reg(self, name):
        return self.uc.reg_read(self.regs[name])

    def _set(self, name, value):
        self.uc.reg_write(self.regs[name], value)

    def run(self, firmware_bytes, reset_device=False):
        from unicorn import UcError
        from unicorn.arm_const import UC_ARM_REG_R0, UC_ARM_REG_R12

        self.state = {
            "instructions": 0, "stop": None, "pending": None, "fault": None,
            "writes": [], "reads": [], "null_reads": [], "stubs": [], "sends": [], "setups": [],
        }
        if reset_device:
            self.uc.mem_write(RAM_BASE, bytes(REQUEST - RAM_BASE))
        self.uc.mem_write(REQUEST, b"\x00" * 0x2000)
        self.uc.mem_write(REQUEST, firmware_bytes)
        self.uc.mem_write(STACK - 0x7000, b"\x00" * 0x8000)
        # A zero gate word takes the epilogue. Word 1 enters the table.
        self.uc.mem_write(self.sites["gate_sram"], le32(1))
        for reg in range(UC_ARM_REG_R0, UC_ARM_REG_R12 + 1):
            self.uc.reg_write(reg, 0)
        self._set("sp", STACK)
        self._set("lr", SENTINEL | 1)
        pc = self.entry | 1
        while self.state["stop"] is None:
            self.state["pending"] = None
            try:
                self.uc.emu_start(pc, SENTINEL)
            except UcError as error:
                if self.state["stop"] is None:
                    self.state["stop"] = "unicorn"
                    self.state["fault"] = {"error": str(error), "pc": word_hex(self._reg("pc"))}
                break
            if self.state["stop"]:
                break
            pending = self.state["pending"]
            if pending is None:
                self.state["stop"] = "returned"
                break
            self._take_stub(pending)
            if self.state["stop"]:
                break
            lr = self._reg("lr")
            pc = lr if lr & 1 else lr | 1
        return self._report()

    def _take_stub(self, address):
        kind = "body-absent"
        if address == self.message:
            kind = "message-pointer"
        elif address == self.send:
            kind = "send"
        elif address == self.setup:
            kind = "setup"
        same = [item for item in self.state["stubs"] if item["address"] == word_hex(address | 1)]
        if len(same) >= STUB_CAP:
            self.state["stop"] = "stub_loop"
            self.state["fault"] = {"address": word_hex(address | 1)}
            return
        r0 = self._reg("r0")
        r1 = self._reg("r1")
        r2 = self._reg("r2")
        entry = {
            "address": word_hex(address | 1),
            "kind": kind,
            "r0": word_hex(r0),
            "r1": word_hex(r1),
            "r2": word_hex(r2),
            "return_r0": word_hex(r0),
        }
        if kind == "message-pointer":
            self._set("r0", REQUEST)
            entry["return_r0"] = word_hex(REQUEST)
            entry["stub"] = "returns the request pointer; body absent"
        elif kind == "send":
            entry["stub"] = "captures r0, r1, r2 and returns; body absent; registers preserved"
            entry["bytes"] = self._capture(r0, r1)
            self.state["sends"].append(entry["bytes"] | {"r0": entry["r0"], "r1": r1 & 0xFFFFFFFF, "r2": entry["r2"]})
        elif kind == "setup":
            entry["stub"] = "returns; body absent; registers preserved"
            self.state["setups"].append({"r0": entry["r0"], "r1": entry["r1"], "r2": entry["r2"]})
        else:
            self._set("r0", 0)
            entry["return_r0"] = "0x00000000"
            entry["stub"] = "returns 0; body absent"
        self.state["stubs"].append(entry)

    def _capture(self, pointer, count):
        count &= 0xFFFFFFFF
        record = {"dword_count": count, "unit": "r1 counted as dwords, inferred"}
        if count == 0 or count > 0x401:
            record["bytes"] = None
            return record
        try:
            blob = bytes(self.uc.mem_read(pointer, count * 4))
        except Exception as error:  # Unicorn raises on an unmapped pointer.
            record["bytes"] = None
            record["error"] = str(error)
            return record
        record["length"] = len(blob)
        record["sha256"] = sha256(blob)
        return record

    def _report(self):
        ranges = coalesce(self.state["writes"])
        writes = []
        for start, end in ranges:
            blob = bytes(self.uc.mem_read(start, end - start))
            writes.append({
                "address": word_hex(start),
                "length": end - start,
                "sha256": sha256(blob),
            })
        reads = coalesce(self.state["reads"])
        span = None
        if reads:
            span = [reads[0][0] - REQUEST, reads[-1][1] - REQUEST]
        return {
            "stop": self.state["stop"],
            "final_pc": word_hex(self._reg("pc")),
            "r0": word_hex(self._reg("r0")),
            "instructions": self.state["instructions"],
            "request_bytes_read": span,
            "null_reads": len(self.state["null_reads"]),
            "setups": self.state["setups"],
            "sends": self.state["sends"],
            "stubs": self.state["stubs"],
            "device_writes": writes,
            "fault": self.state["fault"],
        }


def coalesce(spans):
    if not spans:
        return []
    ordered = sorted((addr, addr + size) for addr, size in spans)
    ranges = [list(ordered[0])]
    for start, end in ordered[1:]:
        if start <= ranges[-1][1]:
            ranges[-1][1] = max(ranges[-1][1], end)
        else:
            ranges.append([start, end])
    return ranges


def public_message(message, formula):
    return {
        "opcode": message["opcode"],
        "header": message["header"],
        "command": message["command"],
        "arguments": message["arguments"],
        "payload_length": message["payload_length"],
        "payload_sha256": message["payload_sha256"],
        "payload_formula": formula,
        "length": message["length"],
        "host_sha256": message["host_sha256"],
    }


def run_rows(machine, rows):
    results = []
    for row in rows:
        report = machine.run(row["message"]["firmware"], reset_device=True)
        results.append({
            "name": row["name"],
            "catalog_name": row["catalog_name"],
            "layout_source": row["layout_source"],
            "request": public_message(row["message"], row["payload_formula"]),
            **report,
        })
    return results


def store_tones(tone0, tone1):
    """Force the two bytes the catalog compares, and leave the ramp elsewhere."""
    first = bytearray(tone0)
    second = bytearray(tone1)
    first[0x55] = 0
    second[0x55] = 1
    return bytes(first), bytes(second)


def host_store_model(first_status, first_byte, second_byte, second_status=0):
    """Model the traced Windows flag-clear branch with synthetic outcomes."""
    events = ["select-slot", "send-tone-0", "tone-0-result"]
    failed = bool(first_status & 0x80000000)
    if not failed:
        events.extend(["send-tone-1", "tone-1-result"])
        failed = bool(second_status & 0x80000000)
    if first_byte != second_byte:
        events.append(f"command-3-value-{int(first_byte == 0)}")
    events.append("return-failure" if failed else "return-success")
    return events


def host_model_checks():
    prefix = ["select-slot", "send-tone-0", "tone-0-result"]
    both = prefix + ["send-tone-1", "tone-1-result"]
    cases = {
        "equal_zero": host_store_model(0, 0, 0),
        "equal_nonzero": host_store_model(0, 1, 1),
        "forward": host_store_model(0, 0, 1),
        "reversed": host_store_model(0, 1, 0),
        "first_failure_equal": host_store_model(0x80000001, 0, 0),
        "first_failure_different": host_store_model(0x80000001, 0, 1),
        "second_failure_equal": host_store_model(0, 0, 0, 0x80000001),
        "second_failure_different": host_store_model(0, 1, 0, 0x80000001),
    }
    expected = {
        "equal_zero": both + ["return-success"],
        "equal_nonzero": both + ["return-success"],
        "forward": both + ["command-3-value-1", "return-success"],
        "reversed": both + ["command-3-value-0", "return-success"],
        "first_failure_equal": prefix + ["return-failure"],
        "first_failure_different": prefix + ["command-3-value-1", "return-failure"],
        "second_failure_equal": both + ["return-failure"],
        "second_failure_different": both + ["command-3-value-0", "return-failure"],
    }
    if cases != expected:
        raise ValueError("synthetic Windows host store model moved")
    sample = host_message(0x04, [0], channel=3, property_byte=2)
    if sample["command"] != "0x04000302":
        raise ValueError("synthetic property input was not applied")
    return cases


def comparison_receiver_probes(machine):
    """Observe query state after synthetic host decisions, with stubbed SRAM."""
    query = host_message(0x21, [3])["firmware"]
    command = lambda value: host_message(0x20, [0, 3, value])["firmware"]
    cases = {}
    # Prime to 1 so a missing command in the equal case is distinguishable
    # from an explicit command 0. Reset between the two cases.
    for name, first, second in (("equal", 0, 0), ("reversed", 1, 0)):
        prime = machine.run(command(1), reset_device=True)
        initial = machine.run(query)
        if initial["stop"] != "returned" or initial["sends"][-1].get("sha256") != STORED_FLAG_DWORD_SHA256:
            raise ValueError(f"{machine.label} {name} initial query mismatch")
        for index, byte in enumerate((first, second)):
            tone = bytearray(ramp(index * 0x80, 0x800))
            tone[0x55] = byte
            tone_run = machine.run(host_message(0x04, [index], bytes(tone))["firmware"])
            if tone_run["stop"] != "returned":
                raise ValueError(f"{machine.label} {name} tone {index} did not return")
        events = host_store_model(0, first, second)
        command_events = [event for event in events if event.startswith("command-3-")]
        applied = None
        if command_events:
            applied = machine.run(command(0))
        observed = machine.run(query)
        expected = STORED_FLAG_DWORD_SHA256 if name == "equal" else ZERO_DWORD_SHA256
        digest = observed["sends"][-1].get("sha256")
        if prime["stop"] != "returned" or observed["stop"] != "returned" or digest != expected:
            raise ValueError(f"{machine.label} {name} command query mismatch")
        if applied is not None and applied["stop"] != "returned":
            raise ValueError(f"{machine.label} reversed command did not return")
        cases[name] = {
            "initial_query_value": 1,
            "host_command_sent": bool(command_events),
            "command_value": 0 if command_events else None,
            "query_value": 1 if name == "equal" else 0,
            "query_value_sha256": digest,
        }
    return cases


def tone_isolation(machine, tone0, tone1):
    """Run receiver dispatcher on synthetic bytes; preserve RAM between calls."""
    base = BASE_PTR[machine.label]
    old0, old1 = bytes([0xa5]) * 0x800, bytes([0x5a]) * 0x800
    machine.uc.mem_write(base, old0 + old1)
    run0 = machine.run(host_message(0x04, [0], tone0)["firmware"])
    half = bytes(machine.uc.mem_read(base, 0x1000))
    run1 = machine.run(host_message(0x04, [1], tone1)["firmware"])
    final = bytes(machine.uc.mem_read(base, 0x1000))
    second0 = bytes([0xc3]) * 0x800
    run2 = machine.run(host_message(0x04, [0], second0)["firmware"])
    replacement = bytes(machine.uc.mem_read(base, 0x1000))
    checks = {
        "first_tone_written": half[:0x800] == tone0,
        "second_tone_preserved_at_halfway": half[0x800:] == old1,
        "first_tone_preserved_after_second": final[:0x800] == tone0,
        "second_tone_written": final[0x800:] == tone1,
        "replacement_first_written": replacement[:0x800] == second0,
        "second_tone_preserved_after_replacement": replacement[0x800:] == tone1,
        "all_returned": all(r["stop"] == "returned" for r in (run0, run1, run2)),
    }
    if not all(checks.values()):
        raise ValueError(f"{machine.label} synthetic tone isolation failed: {checks}")
    return checks


def run_store(machine, tone0, tone1):
    tone0, tone1 = store_tones(tone0, tone1)
    both_differ = tone0[0x55] != tone1[0x55]
    value = 1 if both_differ and tone0[0x55] == 0 else 0
    steps = [
        ("store-0x27", host_message(0x27, [1])),
        ("store-tone-0", host_message(0x04, [0], tone0)),
        ("store-tone-1", host_message(0x04, [1], tone1)),
        ("store-command-3", host_message(0x20, [0, 3, value])),
        ("store-read", host_message(0x00, [0xFFFFFFFF])),
        ("store-query-3", host_message(0x21, [3])),
    ]
    ran = []
    for name, message in steps:
        report = machine.run(message["firmware"])
        ran.append({"name": name, "request": public_message(message, payload_formula(message)), **report})
    tone = bytes(machine.uc.mem_read(BASE_PTR[machine.label], 0x1000))
    return {
        "name": "editor-store",
        "order": ["0x27", "0x04 index 0", "0x04 index 1", "0x20 command 3", "0x00", "0x21 id 3"],
        "command_3_value": value,
        "command_3_rule": "catalog sends 1 when tone byte 0x55 is 0 and the two bytes differ, else 0",
        "tone_byte_0x55_forced": True,
        "tone0_byte_0x55": tone0[0x55],
        "tone1_byte_0x55": tone1[0x55],
        "tone_sram_sha256": sha256(tone),
        "payload_sha256": sha256(tone0 + tone1),
        "tone_sram_matches_payload": sha256(tone) == sha256(tone0 + tone1),
        "steps": ran,
    }


def reply_view(run):
    small = []
    payload = None
    for send in run["sends"]:
        if not send.get("sha256"):
            continue
        row = {"dword_count": send["dword_count"], "length": send["length"], "sha256": send["sha256"]}
        if send["dword_count"] == 1:
            small.append(row)
        else:
            payload = row
    return {
        "setup": run["setups"],
        "dword_sends": small,
        "payload": payload,
        "null_reads": run["null_reads"],
    }


def encoder_fixture(by_image):
    names = [item["name"] for item in by_image["bean_2_00"]["runs"]]
    rows = []
    for name in names:
        pair = {label: next(item for item in by_image[label]["runs"] if item["name"] == name) for label in IMAGES}
        bean = pair["bean_2_00"]
        live = pair["live_2_01"]
        bean_reply = reply_view(bean)
        live_reply = reply_view(live)
        rows.append({
            "name": name,
            "opcode": bean["request"]["opcode"],
            "layout_source": bean["layout_source"],
            "request": bean["request"],
            "bean_stop": bean["stop"],
            "live_stop": live["stop"],
            "bean_reply": bean_reply,
            "live_reply": live_reply,
            "replies_agree": bean_reply == live_reply and bean["stop"] == live["stop"],
        })
    return rows


def catalog(bean_blob, live_blob):
    rows, tone0, tone1 = cases()
    check_headers(rows)
    images = {}
    blobs = {"bean_2_00": bean_blob, "live_2_01": live_blob}
    for label in IMAGES:
        _meta, image = parse_archive(blobs[label], SHA[label])
        machine = Machine(image, label)
        images[label] = {
            "archive_sha256": SHA[label],
            "dispatcher": word_hex(machine.entry),
            "tone_base": word_hex(BASE_PTR[label]),
            "runs": run_rows(machine, rows),
            "editor_store": run_store(Machine(image, label), tone0, tone1),
            "tone_isolation": tone_isolation(Machine(image, label), tone0, tone1),
            "comparison_receiver_probes": comparison_receiver_probes(Machine(image, label)),
        }
    return {
        "audit": "POD X3 opcode dispatcher replies under Unicorn",
        "issue": 509,
        "unicorn": "2.1.4",
        "claim": "emulated in Unicorn with substituted SRAM bodies, a forced gate word, and a zero page; queued reply bytes are emulation output; request layouts follow the GearBox catalog; r1 as a dword count is inferred",
        "coverage": "emulated",
        "synthetic_host_model": host_model_checks(),
        "synthetic_property_input": {
            "channel": FIXTURE_CHANNEL,
            "property_byte": FIXTURE_PROPERTY_BYTE,
            "scope": "fixture input; not a universal librarian counter",
        },
        "memory": {
            "flash": "big-endian file words reversed into little-endian memory at 0x80040000",
            "sram": "zeroed 0x40000000-0x40100000",
            "request": word_hex(REQUEST),
            "stack": word_hex(STACK),
            "stack_excluded_from_device_writes": True,
        },
        "stub_policy": {
            "message": "returns the request pointer",
            "send": "records r0, r1, r2 and the bytes at r0; registers preserved, so r5 stays 0x40",
            "setup": "records r0, r1, r2; registers preserved",
            "other": "r0 = 0; other registers preserved",
            "null_page": "address 0 is a zero page so a load through a 0 return is defined. Those reads are counted and are not device writes",
            "gate": "the flash gate reads a word at 0x40007544 or 0x40007700. A zero word takes the epilogue. The stub stores 1. The real word is absent",
        },
        "images": images,
        "encoder_fixture": encoder_fixture(images),
    }


def assert_executed(result):
    for label in IMAGES:
        image = result["images"][label]
        runs = {item["name"]: item for item in image["runs"]}
        read = runs["read-edit-buffer"]["sends"]
        if read[0].get("sha256") != EDIT_STATUS_SHA256 or read[0]["length"] != 4 or read[1]["dword_count"] != 0x400:
            raise ValueError(f"{label} edit-buffer read reply moved")
        if runs["query-3"]["sends"][-1].get("sha256") != ZERO_DWORD_SHA256:
            raise ValueError(f"{label} isolated query saw a stale command byte")
        command_write = runs["command-3"]["device_writes"][0]
        if command_write.get("sha256") != COMMAND3_BYTE_SHA256 or command_write["length"] != 1:
            raise ValueError(f"{label} command 3 did not store value 1")
        store = image["editor_store"]
        if not store["tone_sram_matches_payload"] or store["command_3_value"] != 1:
            raise ValueError(f"{label} editor store did not keep the payload")
        if store["steps"][-1]["sends"][-1].get("sha256") != STORED_FLAG_DWORD_SHA256:
            raise ValueError(f"{label} query after command 3 did not return 1")
        if not result["encoder_fixture"][0]["replies_agree"]:
            raise ValueError("bean and live read replies diverged")


def pro_fixture_skipped(blob):
    """Count the bean dispatcher on Pro. A hit must be emulated, not skipped."""
    from map_x3_pro import PRODUCT, PRO_SHA256, dispatcher_counts
    meta, image = parse_archive(blob, PRO_SHA256)
    if meta["product_id"] != PRODUCT or meta["version_word"] != "0x02100000":
        raise ValueError("Pro archive product or version moved")
    dispatcher_counts(image)
    return "SKIP: POD X3 Pro 2.10 fixture was not started; bean dispatcher sequences are absent"


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bean", type=Path, required=True)
    parser.add_argument("--live", type=Path, required=True)
    parser.add_argument("--pro", type=Path)
    parser.add_argument("--check", type=Path)
    args = parser.parse_args(argv)
    try:
        result = catalog(args.bean.read_bytes(), args.live.read_bytes())
        assert_executed(result)
        skip = pro_fixture_skipped(args.pro.read_bytes()) if args.pro is not None else None
        if args.check is None:
            print(json.dumps(result, indent=2))
        elif result != json.loads(args.check.read_text()):
            raise ValueError(f"handler replies differ from {args.check}")
        else:
            print("PASS: POD X3 handler replies")
        if skip is not None:
            print(skip)
    except (OSError, ValueError, struct.error, json.JSONDecodeError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    sys.exit(main())
