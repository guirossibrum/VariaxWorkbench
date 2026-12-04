// Optional file-only comparison against the retained Line 6 Edit 3.06 classes.
import cmn.l6java.io.iff.L6IFFUtils;
import cmn.l6java.patch.L6Patch;
import cmn.l6java.patch.L6PatchUtils;
import modules.sharctone.device.podxt.L6PODxtParamMap;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Objects;

public final class VerifyPodxtPresetEdit {
    private static final int LIVE = 0x0003000a;
    private static final int AMP_SLOT = 0x00030000;
    private static final int AMP_MODEL = 0x10010000;
    private static final int DRIVE = 0x00010002;
    private static final int BASS = 0x00010003;

    private static L6Patch load(Path path) throws Exception {
        var patch = L6PatchUtils.LoadPatch(path.toFile());
        if (patch == null || patch.GetTargetMIDIID() != LIVE || patch.GetType() != 0) {
            throw new AssertionError("Original reader did not load a PODxt Live tone: " + path);
        }
        return patch;
    }

    private static void equal(String field, Object expected, Object actual) {
        if (!Objects.equals(expected, actual)) {
            throw new AssertionError(field + ": expected " + expected + ", got " + actual);
        }
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 6) {
            throw new IllegalArgumentException("SOURCE RUST_OUTPUT NEW_JAVA_OUTPUT AMP_HEX DRIVE BASS");
        }
        var sourcePath = Path.of(args[0]);
        var rustPath = Path.of(args[1]);
        var output = Path.of(args[2]);
        var source = load(sourcePath);
        var rust = load(rustPath);
        var name = source.GetName();
        var author = source.GetMeta().GetTag("IAUT");
        var notes = source.GetMeta().GetTag("ICMT");
        if (author == null || author.isEmpty() || notes == null || notes.isEmpty()) {
            throw new AssertionError("Synthetic source must contain author and notes");
        }

        int amp = Integer.parseUnsignedInt(args[3], 16);
        float drive = Float.parseFloat(args[4]);
        float bass = Float.parseFloat(args[5]);
        var map = new L6PODxtParamMap(LIVE);
        var selected = map.SetParam(source, AMP_MODEL, amp);
        if (!selected || !map.SetParamValueFloat(source, DRIVE, drive)
                || !map.SetParamValueFloat(source, BASS, bass)) {
            throw new AssertionError("Original map refused a synthetic valid edit");
        }
        var scratch = Files.createTempDirectory(output.toAbsolutePath().getParent(), "podxt-oracle-");
        var staged = scratch.resolve("original.l6t");
        try {
            L6IFFUtils.SaveFile(staged.toFile(), source);
            Files.createLink(output, staged);
        } finally {
            Files.deleteIfExists(staged);
            Files.delete(scratch);
        }
        var java = load(output);
        for (var patch : new L6Patch[] {source, rust, java}) {
            equal("amp model", amp, patch.GetModel(AMP_SLOT).GetID());
            equal("drive", Float.floatToRawIntBits(drive),
                    Float.floatToRawIntBits(map.GetParamValueFloat(patch, DRIVE)));
            equal("bass", Float.floatToRawIntBits(bass),
                    Float.floatToRawIntBits(map.GetParamValueFloat(patch, BASS)));
            equal("name", name, patch.GetName());
            equal("author", author, patch.GetMeta().GetTag("IAUT"));
            equal("notes", notes, patch.GetMeta().GetTag("ICMT"));
        }
        System.out.printf("Line 6 Edit loaded both edited files: amp=%08x drive=%s bass=%s%n",
                amp, drive, bass);
        System.out.printf("Rust and Java serializer bytes match: %s%n",
                Files.mismatch(rustPath, output) == -1);
    }
}
