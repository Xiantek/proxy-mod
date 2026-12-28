package com.xiantek.proxymod.mixin;

import com.xiantek.proxymod.ProxyMod;
import net.minecraft.client.multiplayer.ServerStatusPinger;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** The fallback ping for pre-1.7 servers opens its own direct connection, which would reveal the real IP. */
@Mixin(ServerStatusPinger.class)
abstract class ServerStatusPingerMixin {
    @Inject(method = "pingLegacyServer", at = @At("HEAD"), cancellable = true)
    private void proxymod$skipDirectPing(CallbackInfo ci) {
        if (ProxyMod.config().isActive()) {
            ci.cancel();
        }
    }
}
