package com.xiantek.proxymod.mixin;

import com.xiantek.proxymod.JavaProxy;
import com.xiantek.proxymod.ProxyConfig;
import com.xiantek.proxymod.ProxyMod;
import net.minecraft.util.HttpUtil;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyVariable;

import java.net.Proxy;

/** Server resource packs are often hosted by the server itself, so a direct download would reveal the real IP. */
@Mixin(HttpUtil.class)
abstract class HttpUtilMixin {
    @ModifyVariable(method = "downloadFile", at = @At("HEAD"), argsOnly = true)
    private static Proxy proxymod$downloadThroughProxy(Proxy original) {
        ProxyConfig config = ProxyMod.config();
        return config.isActive() ? JavaProxy.of(config) : original;
    }
}
