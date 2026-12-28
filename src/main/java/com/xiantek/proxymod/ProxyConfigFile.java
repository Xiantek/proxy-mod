package com.xiantek.proxymod;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonParseException;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;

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
            if (config == null) {
                throw new IOException("Empty proxy config");
            }
            return config;
        } catch (JsonParseException e) {
            throw new IOException("Malformed proxy config", e);
        }
    }

    static void save(Path file, ProxyConfig config) throws IOException {
        Path directory = file.toAbsolutePath().getParent();
        Files.createDirectories(directory);
        // A temporary file is readable by its owner only, which matters because of the password. Moving it
        // into place means that a crash cannot leave a half-written config behind.
        Path temporary = Files.createTempFile(directory, "proxymod", ".tmp");
        try {
            Files.writeString(temporary, GSON.toJson(config));
            Files.move(temporary, file, StandardCopyOption.REPLACE_EXISTING);
        } finally {
            Files.deleteIfExists(temporary);
        }
    }
}
