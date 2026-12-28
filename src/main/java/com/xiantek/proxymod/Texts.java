package com.xiantek.proxymod;

import net.minecraft.client.Minecraft;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MutableComponent;

/** Mod translations need Fabric API; two languages in code keep the mod free of dependencies. */
public final class Texts {
    private Texts() {
    }

    public static MutableComponent of(String english, String polish) {
        boolean isPolish = Minecraft.getInstance().getLanguageManager().getSelected().startsWith("pl");
        return Component.literal(isPolish ? polish : english);
    }

    public static MutableComponent of(ProxyFailure failure) {
        return of(failure.english, failure.polish);
    }

    public static Component menuButton() {
        return ProxyMod.config().isActive() ? of("Proxy: ON", "Proxy: WŁ.") : of("Proxy: OFF", "Proxy: WYŁ.");
    }
}
