package nuviomemento.agent;

import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassModel;
import java.lang.classfile.CodeBuilder;
import java.lang.classfile.Label;
import java.lang.classfile.MethodModel;
import java.lang.classfile.TypeKind;
import java.lang.constant.ClassDesc;
import java.lang.constant.ConstantDescs;
import java.lang.constant.MethodTypeDesc;
import java.lang.instrument.ClassFileTransformer;
import java.security.ProtectionDomain;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * Renames a few native methods of Nuvio's player bridge and puts a wrapper with the old name in
 * front of each. The arguments are boxed and handled by {@link Hooks}, which looks at their types
 * and not at their positions, so a changed parameter list in a later Nuvio still works.
 */
final class BridgeTransformer implements ClassFileTransformer {
    static final String PREFIX = "nuviomemento$";
    static final String TARGET = "com/nuvio/app/features/player/desktop/NativePlayerBridge";
    static final Set<String> HOOKED = Set.of(
        "create", "dispose", "warmupWebView2", "subtitleTracksJson", "setSubtitleVisible");

    private static final Map<String, String> FLAGS = Map.of(
        "create", "create", "dispose", "dispose", "subtitleTracksJson", "tracks", "setSubtitleVisible", "visible");

    private static final ClassDesc OBJECT = ConstantDescs.CD_Object;
    private static final ClassDesc OBJECTS = OBJECT.arrayType();
    private static final ClassDesc HOOKS = ClassDesc.of("nuviomemento.agent.Hooks");
    private static final MethodTypeDesc BEFORE =
        MethodTypeDesc.of(OBJECTS, ConstantDescs.CD_String, OBJECT, OBJECTS);
    private static final MethodTypeDesc AFTER =
        MethodTypeDesc.of(OBJECT, ConstantDescs.CD_String, OBJECT, OBJECTS, OBJECT);

    @Override
    public byte[] transform(ClassLoader loader, String name, Class<?> redefined, ProtectionDomain domain, byte[] bytes) {
        if (!TARGET.equals(name)) return null;
        try {
            Set<String> found = new HashSet<>();
            byte[] out = rewrite(bytes, found);
            FLAGS.forEach((method, flag) -> {
                if (!found.contains(method)) Backend.flag(flag, "no native method " + method);
            });
            Log.info("wrapped " + found);
            return found.contains("create") ? out : null;
        } catch (Throwable t) {
            Log.warn("could not wrap the player bridge", t);
            Backend.flag("create", "the bridge could not be wrapped: " + t);
            return null;
        }
    }

    static byte[] rewrite(byte[] bytes, Set<String> found) {
        ClassFile classFile = ClassFile.of();
        ClassModel model = classFile.parse(bytes);
        ClassDesc self = model.thisClass().asSymbol();
        return classFile.transformClass(model, (builder, element) -> {
            if (element instanceof MethodModel method
                && (method.flags().flagsMask() & ClassFile.ACC_NATIVE) != 0
                && HOOKED.contains(method.methodName().stringValue())) {
                String name = method.methodName().stringValue();
                MethodTypeDesc type = method.methodTypeSymbol();
                int flags = method.flags().flagsMask();
                boolean isStatic = (flags & ClassFile.ACC_STATIC) != 0;
                int hidden = (flags & ~(ClassFile.ACC_PUBLIC | ClassFile.ACC_PROTECTED)) | ClassFile.ACC_PRIVATE;
                builder.withMethod(PREFIX + name, type, hidden, m -> {});
                builder.withMethod(name, type, flags & ~ClassFile.ACC_NATIVE,
                    m -> m.withCode(code -> wrapper(code, self, name, type, isStatic)));
                found.add(name);
            } else {
                builder.with(element);
            }
        });
    }

    private static void wrapper(CodeBuilder code, ClassDesc self, String name, MethodTypeDesc type, boolean isStatic) {
        List<ClassDesc> params = type.parameterList();
        code.loadConstant(name);
        loadSelf(code, isStatic);
        code.loadConstant(params.size()).anewarray(OBJECT);
        for (int i = 0; i < params.size(); i++) {
            code.dup().loadConstant(i);
            code.loadLocal(TypeKind.from(params.get(i)), code.parameterSlot(i));
            box(code, params.get(i));
            code.aastore();
        }
        code.invokestatic(HOOKS, "before", BEFORE);
        int args = code.allocateLocal(TypeKind.REFERENCE);
        int result = code.allocateLocal(TypeKind.REFERENCE);
        code.astore(args);

        // A null answer means the hook took care of the call.
        Label call = code.newLabel();
        code.aload(args).ifnonnull(call);
        returnDefault(code, type.returnType());
        code.labelBinding(call);

        if (!isStatic) code.aload(0);
        for (int i = 0; i < params.size(); i++) {
            code.aload(args).loadConstant(i).aaload();
            unbox(code, params.get(i));
        }
        if (isStatic) code.invokestatic(self, PREFIX + name, type);
        else code.invokespecial(self, PREFIX + name, type);
        box(code, type.returnType());
        code.astore(result);

        code.loadConstant(name);
        loadSelf(code, isStatic);
        code.aload(args).aload(result).invokestatic(HOOKS, "after", AFTER);
        if (type.returnType().equals(ConstantDescs.CD_void)) {
            code.pop().return_();
        } else {
            unbox(code, type.returnType());
            code.return_(TypeKind.from(type.returnType()));
        }
    }

    private static void loadSelf(CodeBuilder code, boolean isStatic) {
        if (isStatic) code.aconst_null();
        else code.aload(0);
    }

    private static void returnDefault(CodeBuilder code, ClassDesc type) {
        switch (TypeKind.from(type)) {
            case VOID -> code.return_();
            case LONG -> code.lconst_0().lreturn();
            case FLOAT -> code.fconst_0().freturn();
            case DOUBLE -> code.dconst_0().dreturn();
            case REFERENCE -> code.aconst_null().areturn();
            default -> code.iconst_0().ireturn();
        }
    }

    private static ClassDesc wrapperOf(ClassDesc primitive) {
        return switch (primitive.descriptorString()) {
            case "Z" -> ConstantDescs.CD_Boolean;
            case "B" -> ConstantDescs.CD_Byte;
            case "C" -> ConstantDescs.CD_Character;
            case "S" -> ConstantDescs.CD_Short;
            case "I" -> ConstantDescs.CD_Integer;
            case "J" -> ConstantDescs.CD_Long;
            case "F" -> ConstantDescs.CD_Float;
            case "D" -> ConstantDescs.CD_Double;
            default -> throw new IllegalArgumentException(primitive.descriptorString());
        };
    }

    private static void box(CodeBuilder code, ClassDesc type) {
        if (type.equals(ConstantDescs.CD_void)) code.aconst_null();
        else if (type.isPrimitive()) {
            ClassDesc wrapper = wrapperOf(type);
            code.invokestatic(wrapper, "valueOf", MethodTypeDesc.of(wrapper, type));
        }
    }

    private static void unbox(CodeBuilder code, ClassDesc type) {
        if (type.isPrimitive()) {
            ClassDesc wrapper = wrapperOf(type);
            code.checkcast(wrapper).invokevirtual(wrapper, type.displayName() + "Value", MethodTypeDesc.of(type));
        } else if (!type.equals(OBJECT)) {
            code.checkcast(type);
        }
    }
}
