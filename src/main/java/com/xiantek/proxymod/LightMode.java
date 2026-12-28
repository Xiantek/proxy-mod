package com.xiantek.proxymod;

import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.CloudStatus;
import net.minecraft.client.GraphicsPreset;
import net.minecraft.client.Minecraft;
import net.minecraft.client.Options;
import net.minecraft.server.level.ParticleStatus;
import net.minecraft.util.Util;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * Makes several game windows usable on a weak computer: light graphics settings everywhere, and almost no drawing in
 * the windows that are not in use. The game itself keeps running at its normal speed of 20 ticks per second.
 */
public final class LightMode {
    /** Loops per second in the background. Two per tick keep the ticks evenly spaced. */
    public static final int BACKGROUND_LOOPS = 40;
    private static final long BACKGROUND_FRAME_MS = 1000;
    private static final long MINIMIZED_FRAME_MS = 10_000;

    private static volatile boolean enabled;
    private static long lastFrame;

    private LightMode() {
    }

    static void load() {
        enabled = Files.exists(backupFile());
    }

    public static boolean isEnabled() {
        return enabled;
    }

    public static boolean inBackground(Minecraft minecraft) {
        return enabled && minecraft.level != null && minecraft.getOverlay() == null && !minecraft.isWindowActive();
    }

    /** Asked once per loop: whether this one goes without drawing. */
    public static boolean skipsFrame(Minecraft minecraft) {
        long now = Util.getMillis();
        long pause = minecraft.getWindow().isMinimized() ? MINIMIZED_FRAME_MS : BACKGROUND_FRAME_MS;
        if (inBackground(minecraft) && now - lastFrame < pause) {
            return true;
        }
        lastFrame = now;
        return false;
    }

    /** Turns the mode on or off. The player's own graphics settings come back when it is turned off. */
    public static void toggle(Minecraft minecraft) {
        Options options = minecraft.options;
        Path optionsFile = options.getFile().toPath();
        try {
            options.save();
            List<String> before = Files.readAllLines(optionsFile);
            if (enabled) {
                Files.write(optionsFile, merge(before, Files.readAllLines(backupFile())));
                options.load();
                Files.delete(backupFile());
                enabled = false;
            } else {
                // Written first, so that a crash cannot lose the player's settings.
                Files.createDirectories(backupFile().getParent());
                Files.write(backupFile(), before);
                apply(options);
                options.save();
                Files.write(backupFile(), changed(before, Files.readAllLines(optionsFile)));
                enabled = true;
            }
        } catch (IOException e) {
            ProxyMod.LOGGER.error("Could not switch the light mode", e);
        }
        if (minecraft.level != null) {
            minecraft.levelRenderer.allChanged();
        }
    }

    private static void apply(Options options) {
        options.renderDistance().set(Math.min(3, options.renderDistance().get()));
        options.simulationDistance().set(5);
        options.framerateLimit().set(30);
        options.enableVsync().set(false);
        options.cloudStatus().set(CloudStatus.OFF);
        options.particles().set(ParticleStatus.MINIMAL);
        options.entityShadows().set(false);
        options.entityDistanceScaling().set(0.5);
        options.biomeBlendRadius().set(0);
        options.ambientOcclusion().set(false);
        options.cutoutLeaves().set(false);
        options.improvedTransparency().set(false);
        options.weatherRadius().set(3);
        options.vignette().set(false);
        options.menuBackgroundBlurriness().set(0);
        options.chunkSectionFadeInTime().set(0.0);
        options.graphicsPreset().set(GraphicsPreset.CUSTOM);
        // Otherwise every window left in the background opens the game menu.
        options.pauseOnLostFocus = false;
    }

    /** Lines of the old settings whose value is different in the new ones. */
    static List<String> changed(List<String> before, List<String> after) {
        return before.stream().filter(line -> !after.contains(line)).toList();
    }

    /** The current settings with the saved ones put back; everything else stays as it is now. */
    static List<String> merge(List<String> current, List<String> saved) {
        Map<String, String> byKey = new LinkedHashMap<>();
        current.forEach(line -> byKey.put(key(line), line));
        saved.forEach(line -> byKey.put(key(line), line));
        return new ArrayList<>(byKey.values());
    }

    private static String key(String line) {
        int colon = line.indexOf(':');
        return colon < 0 ? line : line.substring(0, colon);
    }

    /** Exists exactly while the mode is on. */
    private static Path backupFile() {
        return FabricLoader.getInstance().getConfigDir().resolve("proxymod-my-graphics.txt");
    }
}
