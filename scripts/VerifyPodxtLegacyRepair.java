// Offline oracle for synthetic tone fixtures; invokes only the named file repair.
import cmn.l6java.patch.L6Patch;
import cmn.l6java.patch.L6PatchUtils;
import java.io.File;
import java.lang.reflect.Method;
import line6editbase.tonetranslation.L6TonePatcher;

class VerifyPodxtLegacyRepair {
    public static void main(String[] args) throws Exception {
        L6Patch patch = L6PatchUtils.LoadPatch(new File(args[0]));
        if (patch == null) throw new IllegalArgumentException("not a tone");
        Method repair = L6TonePatcher.class.getDeclaredMethod(args[1], L6Patch.class);
        repair.setAccessible(true);
        repair.invoke(new L6TonePatcher(), patch);
        for (int i = 2; i < args.length; i++) {
            String[] pair = args[i].split(":");
            int slot = Integer.parseUnsignedInt(pair[0], 16);
            int id = Integer.parseUnsignedInt(pair[1], 16);
            var model = patch.GetModel(slot);
            var param = model == null ? null : model.FindParam(id, false);
            if (param == null) System.out.printf("%s absent%n", args[i]);
            else System.out.printf("%s %d %08x%n", args[i], param.GetValueType(), param.GetValue());
        }
    }
}
