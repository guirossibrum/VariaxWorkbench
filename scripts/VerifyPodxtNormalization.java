// Offline normalization oracle. Input and output are synthetic files only.
import cmn.l6java.patch.L6Patch;
import cmn.l6java.patch.L6PatchUtils;
import cmn.l6java.patch.L6Model;
import cmn.l6java.io.iff.L6IFFUtils;
import java.io.File;
import modules.sharctone.device.podxt.L6PODxtParamMap;

class VerifyPodxtNormalization {
    public static void main(String[] args) throws Exception {
        L6Patch patch = L6PatchUtils.LoadPatch(new File(args[0]));
        if (patch == null) throw new IllegalArgumentException("not a tone");
        var map = new L6PODxtParamMap(0x0003000a);
        int[] ids = map.GetAllParamIDs();
        int count = Integer.parseInt(args[1]);
        if (count < 0 || count > ids.length) throw new IllegalArgumentException("bad count");
        if (args.length == 3 && args[2].equals("--selectors")) {
            for (int id : ids) System.out.printf("%08x%n", id);
            return;
        }
        for (int i = 0; i < count; i++) map.SetParam(patch, ids[i], map.GetParam(patch, ids[i]));
        if (args.length == 4 && args[2].equals("--save")) {
            L6IFFUtils.SaveFile(new File(args[3]), patch);
            return;
        }
        if (args.length == 3 && args[2].equals("--dump")) {
            var iterator = patch.GetModelIterator();
            while (iterator.hasNext()) {
                var model = (L6Model) iterator.next();
                System.out.printf("MODEL %08x %08x %d%n", model.GetSlot(), model.GetID(), model.IsEnabled() ? 1 : 0);
                for (int i = 0; i < model.NumParams(); i++) {
                    var p = model.GetParamByIndex(i);
                    System.out.printf("PARM %08x %08x %d %08x%n", model.GetSlot(), p.GetID(), p.GetValueType(), p.GetValue());
                }
            }
            return;
        }
        for (int i = 2; i < args.length; i++) {
            String[] parts = args[i].split(":");
            int slot = Integer.parseUnsignedInt(parts[0], 16);
            var model = patch.GetModel(slot);
            if (model == null) { System.out.printf("%s absent%n", args[i]); continue; }
            if (parts.length == 1) {
                System.out.printf("%s model %08x %d%n", args[i], model.GetID(), model.IsEnabled() ? 1 : 0);
            } else {
                int id = Integer.parseUnsignedInt(parts[1], 16);
                var parameter = model.FindParam(id, false);
                if (parameter == null) System.out.printf("%s absent%n", args[i]);
                else System.out.printf("%s %d %08x%n", args[i], parameter.GetValueType(), parameter.GetValue());
            }
        }
    }
}
