// Offline Line 6 Edit compatibility check for a supplied synthetic tone.
import cmn.l6java.patch.L6Patch;
import cmn.l6java.patch.L6PatchUtils;
import java.io.File;

class PodxtCompatibility {
    public static void main(String[] args) throws Exception {
        L6Patch patch = L6PatchUtils.LoadPatch(new File(args[0]));
        if (patch == null) throw new IllegalArgumentException("not a patch");
        System.out.println(line6editbase.tonetranslation.L6ToneCompatibilityFilter.GetCompatibility(
            patch.GetTargetMIDIID(), 0x0003000a));
    }
}
