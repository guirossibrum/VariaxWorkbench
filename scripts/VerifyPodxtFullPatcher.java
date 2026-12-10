// Full Line 6 Edit patcher oracle using an inert device descriptor; no device I/O.
import cmn.l6java.core.L6Version;
import cmn.l6java.io.iff.L6IFFUtils;
import cmn.l6java.device.L6Device;
import cmn.l6java.midi.L6MIDITranscoder;
import cmn.l6java.patch.L6Model;
import cmn.l6java.patch.L6ParamMap;
import cmn.l6java.patch.L6Patch;
import cmn.l6java.patch.L6PatchManager;
import cmn.l6java.patch.L6PatchFilter;
import cmn.l6java.patch.L6PatchUtils;
import java.io.File;
import line6editbase.tonetranslation.L6TonePatcher;
import modules.sharctone.device.podxt.L6PODxtParamMap;
import modules.sharctone.device.tonetranslation.L6SharcToneModelSubstitution;

class VerifyPodxtFullPatcher {
    static class InertDevice extends L6Device {
        private final L6PODxtParamMap map = new L6PODxtParamMap(0x0003000a);
        InertDevice() { super(null, false); }
        public DeviceTopology GetTopology() { throw new AssertionError("device operation"); }
        public int GetDeviceID() { return 0x0003000a; }
        public String GetName() { return "synthetic"; }
        public L6PatchManager GetPatchManager() { throw new AssertionError("device operation"); }
        public L6ParamMap GetParamMap() { return map; }
        public L6MIDITranscoder GetMIDITranscoder() { throw new AssertionError("device operation"); }
        public int CheckConnectionStatus() { throw new AssertionError("device operation"); }
        public boolean PollConnection() { throw new AssertionError("device operation"); }
        public int GetConnectionPollInterval() { throw new AssertionError("device operation"); }
        public void OnReconnect() { throw new AssertionError("device operation"); }
        public void OnDisconnect() { throw new AssertionError("device operation"); }
        public boolean OnInit() { throw new AssertionError("device operation"); }
        public void OnClose() { throw new AssertionError("device operation"); }
        public long GetDeviceCapabilities() { throw new AssertionError("device operation"); }
    }
    public static void main(String[] args) throws Exception {
        L6Patch.SetDefaultCreatorApp("Line 6 Edit");
        L6Patch.SetDefaultCreatorAppVersion(L6Version.ParseVersionString("3.06.0"));
        L6Patch patch = L6PatchUtils.LoadPatch(new File(args[0]));
        if (patch == null) throw new IllegalArgumentException("not a tone");
        System.out.printf("CREATOR_BEFORE %s %08x%n", patch.GetCreatorApp(), patch.GetCreatorAppVersion());
        if (args.length < 2 || !args[1].equals("--read")) {
            new L6TonePatcher().TranslatePatch(null, patch, new InertDevice());
        }
        if (args.length >= 2 && (args[1].equals("--bass") || args[1].equals("--bass-save"))) {
            new L6SharcToneModelSubstitution().TranslatePatch(new L6PatchFilter.PatchTranslationInfo(), patch, new InertDevice());
        }
        if (args.length == 3 && (args[1].equals("--save") || args[1].equals("--bass-save"))) {
            L6IFFUtils.SaveFile(new File(args[2]), patch);
        }
        System.out.printf("CREATOR_AFTER %s %08x%n", patch.GetCreatorApp(), patch.GetCreatorAppVersion());
        var iterator = patch.GetModelIterator();
        while (iterator.hasNext()) {
            var model = (L6Model) iterator.next();
            System.out.printf("MODEL %08x %08x %d%n", model.GetSlot(), model.GetID(), model.IsEnabled() ? 1 : 0);
            for (int i = 0; i < model.NumParams(); i++) {
                var p = model.GetParamByIndex(i);
                System.out.printf("PARM %08x %08x %d %08x%n", model.GetSlot(), p.GetID(), p.GetValueType(), p.GetValue());
            }
        }
    }
}
