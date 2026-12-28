package com.xiantek.proxymod.mixin;

import com.xiantek.proxymod.ProxyMod;
import com.xiantek.proxymod.ProxyRouter;
import io.netty.channel.ChannelPipeline;
import net.minecraft.network.BandwidthDebugMonitor;
import net.minecraft.network.Connection;
import net.minecraft.network.protocol.PacketFlow;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Every client connection, both joining a server and pinging the server list, is set up here. */
@Mixin(Connection.class)
abstract class ConnectionMixin {
    @Inject(method = "configureSerialization", at = @At("HEAD"))
    private static void proxymod$routeThroughProxy(ChannelPipeline pipeline, PacketFlow flow, boolean memoryOnly,
                                                   BandwidthDebugMonitor monitor, CallbackInfo ci) {
        if (flow == PacketFlow.CLIENTBOUND && !memoryOnly) {
            ProxyRouter.install(pipeline, ProxyMod.config());
        }
    }
}
