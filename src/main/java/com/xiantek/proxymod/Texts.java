package com.xiantek.proxymod;

import net.minecraft.ChatFormatting;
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

    public static Component lightButton() {
        return LightMode.isEnabled() ? of("Light mode: ON", "Tryb lekki: WŁ.").withStyle(ChatFormatting.GREEN)
                : of("Light mode: OFF", "Tryb lekki: WYŁ.");
    }

    public static Component lightHint() {
        return of("For playing in several windows at once. Lowers the graphics settings, and windows you are not using "
                        + "stop drawing. The game in them keeps running. Turning it off restores your settings.",
                "Gdy grasz w kilku oknach naraz. Obniża grafikę, a okna, których nie używasz, przestają rysować. "
                        + "Gra w nich działa dalej. Po wyłączeniu wracają Twoje ustawienia.");
    }

    public static Component menuButton() {
        ProxyConfig config = ProxyMod.config();
        if (!config.enabled()) {
            return of("Proxy: OFF", "Proxy: WYŁ.");
        }
        return config.isUsable() ? of("Proxy: ON", "Proxy: WŁ.")
                : of("Proxy: ERROR", "Proxy: BŁĄD").withStyle(ChatFormatting.RED);
    }
}
