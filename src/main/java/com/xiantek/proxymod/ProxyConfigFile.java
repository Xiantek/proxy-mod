package com.xiantek.proxymod;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonParseException;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;

final class ProxyConfigFile {
    private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();

    private ProxyConfigFile() {
    }

    static ProxyConfig load(Path file) throws IOException {
        if (Files.notExists(file)) {
            return ProxyConfig.EMPTY;
        }
        try {
            ProxyConfig config = GSON.fromJson(Files.readString(file), ProxyConfig.class);
            return config == null ? ProxyConfig.EMPTY : config;
        } catch (JsonParseException e) {
            throw new IOException("Malformed proxy config", e);
        }
    }

    static void save(Path file, ProxyConfig config) throws IOException {
        Files.createDirectories(file.toAbsolutePath().getParent());
        Files.writeString(file, GSON.toJson(config));
    }
}
