package study.agent;

import java.lang.instrument.Instrumentation;

/**
 * Loaded into Nuvio through JAVA_TOOL_OPTIONS. Nothing on disk is changed: the player bridge
 * is wrapped in memory, every start, so a Nuvio update cannot remove the mod.
 *
 * Every step fails open. If anything here goes wrong, Nuvio plays as if the agent was absent.
 */
public final class Agent {
    private Agent() {}

    public static void premain(String args, Instrumentation inst) {
        try {
            if (!Backend.configure()) return;
            Brand.start(inst);
            inst.addTransformer(new BrandTransformer(), false);
            BridgeTransformer bridge = new BridgeTransformer();
            inst.addTransformer(bridge, false);
            inst.setNativeMethodPrefix(bridge, BridgeTransformer.PREFIX);
            if (Backend.HIDE_NUVIO_UPDATER) inst.addTransformer(new UpdaterTransformer(), false);
            if (Backend.SETTINGS) {
                SettingsTransformer settings = new SettingsTransformer();
                inst.addTransformer(settings, false);
                settings.start();
            }
            Log.info("agent loaded");
        } catch (Throwable t) {
            Log.warn("agent disabled", t);
        }
    }
}
