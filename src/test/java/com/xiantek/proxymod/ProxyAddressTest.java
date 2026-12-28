package com.xiantek.proxymod;

import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.ValueSource;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;

class ProxyAddressTest {
    @Test
    void plainHostAndPort() {
        assertEquals(new ProxyAddress(null, "1.2.3.4", 1080, null, null), ProxyAddress.parse(" 1.2.3.4:1080 "));
    }

    @Test
    void credentialsAfterThePort() {
        assertEquals(new ProxyAddress(null, "proxy.example.com", 8080, "user", "pa:ss"),
                ProxyAddress.parse("proxy.example.com:8080:user:pa:ss"));
    }

    @Test
    void url() {
        assertEquals(new ProxyAddress(ProxyType.SOCKS5, "1.2.3.4", 1080, "user", "p@ss"),
                ProxyAddress.parse("socks5://user:p@ss@1.2.3.4:1080"));
        assertEquals(ProxyType.SOCKS4, ProxyAddress.parse("socks4://1.2.3.4:1080").type());
        assertEquals(ProxyType.HTTP, ProxyAddress.parse("HTTP://1.2.3.4:3128/").type());
    }

    @Test
    void ipv6() {
        ProxyAddress parsed = ProxyAddress.parse("[2001:db8::1]:1080");
        assertEquals("2001:db8::1", parsed.host());
        assertEquals("[2001:db8::1]:1080",
                new ProxyConfig(true, ProxyType.SOCKS5, parsed.host(), parsed.port(), "", "").address());
    }

    @ParameterizedTest
    @ValueSource(strings = {"", "1.2.3.4", "1.2.3.4:", ":1080", "1.2.3.4:abc", "1.2.3.4:0", "1.2.3.4:70000",
            "1.2.3.4:1080:user", "ftp://1.2.3.4:21", "a b:1080", "[::1]"})
    void rejectsUnusableInput(String input) {
        assertThrows(IllegalArgumentException.class, () -> ProxyAddress.parse(input));
    }
}
