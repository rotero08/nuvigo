package nuviomemento.agent;

import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassModel;
import java.lang.classfile.MethodModel;
import java.lang.instrument.ClassFileTransformer;
import java.security.ProtectionDomain;

/**
 * nuvio-memento installs Nuvio updates itself, so Nuvio's own update dialog is told that updating
 * is not supported here. Only used while automatic updates are on in the config file.
 */
final class UpdaterTransformer implements ClassFileTransformer {
    private static final String TARGET = "com/nuvio/app/features/updater/AppUpdaterPlatform";

    @Override
    public byte[] transform(ClassLoader loader, String name, Class<?> redefined, ProtectionDomain domain, byte[] bytes) {
        if (!TARGET.equals(name)) return null;
        try {
            ClassFile classFile = ClassFile.of();
            ClassModel model = classFile.parse(bytes);
            return classFile.transformClass(model, (builder, element) -> {
                if (element instanceof MethodModel method
                    && method.methodName().equalsString("isSupported")
                    && method.methodType().equalsString("()Z")) {
                    builder.withMethod("isSupported", method.methodTypeSymbol(), method.flags().flagsMask(),
                        m -> m.withCode(code -> code.iconst_0().ireturn()));
                } else {
                    builder.with(element);
                }
            });
        } catch (Throwable t) {
            Log.warn("updater", t);
            Backend.flag("updater", t);
            return null;
        }
    }
}
