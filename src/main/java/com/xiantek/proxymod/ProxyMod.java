package com.xiantek.proxymod;

import net.fabricmc.api.ClientModInitializer;
import net.fabricmc.loader.api.FabricLoader;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

import java.io.IOException;
import java.nio.file.Path;

public final class ProxyMod implements ClientModInitializer {
    public static final Logger LOGGER = LoggerFactory.getLogger("proxymod");

    private static volatile ProxyConfig config = ProxyConfig.EMPTY;

    @Override
    public void onInitializeClient() {
        try {
            config = ProxyConfigFile.load(configFile());
        } catch (IOException e) {
            config = ProxyConfig.BROKEN;
            LOGGER.error("Could not read the proxy config, servers are blocked until it is set again", e);
        }
        LightMode.load();
        JavaProxy.installAuthenticator(ProxyMod::config);
        ProxyHost.prepare(config);
        LOGGER.info("Loaded {}", config);
    }

    public static ProxyConfig config() {
        return config;
    }

    /** Applies the settings to every connection opened from now on and stores them on disk. */
    public static void setConfig(ProxyConfig newConfig) {
        config = newConfig;
        ProxyHost.prepare(newConfig);
        try {
            ProxyConfigFile.save(configFile(), newConfig);
        } catch (IOException e) {
            LOGGER.error("Could not save the proxy config", e);
        }
    }

    private static Path configFile() {
        return FabricLoader.getInstance().getConfigDir().resolve("proxymod.json");
    }
}
