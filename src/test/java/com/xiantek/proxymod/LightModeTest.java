package com.xiantek.proxymod;

import org.junit.jupiter.api.Test;

import java.util.List;

import static org.junit.jupiter.api.Assertions.assertEquals;

class LightModeTest {
    @Test
    void restoresOnlyWhatTheModeChanged() {
        List<String> before = List.of("renderDistance:12", "key_key.jump:key.keyboard.space", "ao:true");
        List<String> light = List.of("renderDistance:3", "key_key.jump:key.keyboard.space", "ao:false");
        List<String> saved = LightMode.changed(before, light);
        assertEquals(List.of("renderDistance:12", "ao:true"), saved);

        List<String> later = List.of("renderDistance:3", "key_key.jump:key.keyboard.j", "ao:false");
        assertEquals(List.of("renderDistance:12", "key_key.jump:key.keyboard.j", "ao:true"), LightMode.merge(later, saved));
    }
}
