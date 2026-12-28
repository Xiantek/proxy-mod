package com.xiantek.proxymod.mixin;

import com.xiantek.proxymod.ProxyFailure;
import com.xiantek.proxymod.ProxyMod;
import com.xiantek.proxymod.ProxyRouter;
import com.xiantek.proxymod.Texts;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelPipeline;
import io.netty.handler.proxy.ProxyConnectException;
import net.minecraft.network.BandwidthDebugMonitor;
import net.minecraft.network.Connection;
import net.minecraft.network.DisconnectionDetails;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.PacketFlow;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Every client connection, both joining a server and pinging the server list, is set up here. */
@Mixin(Connection.class)
abstract class ConnectionMixin {
    @Shadow
    private volatile PacketListener disconnectListener;

    @Shadow
    private volatile PacketListener packetListener;

    @Shadow
    private DisconnectionDetails disconnectionDetails;

    @Inject(method = "configureSerialization", at = @At("HEAD"))
    private static void proxymod$routeThroughProxy(ChannelPipeline pipeline, PacketFlow flow, boolean memoryOnly,
                                                   BandwidthDebugMonitor monitor, CallbackInfo ci) {
        if (flow == PacketFlow.CLIENTBOUND && !memoryOnly) {
            ProxyRouter.install(pipeline, ProxyMod.config(), failure -> Texts.of(failure).getString());
        }
    }

    /** Shows a readable reason instead of "Internal Exception: io.netty.handler.proxy...". */
    @Inject(method = "exceptionCaught", at = @At("HEAD"), cancellable = true)
    private void proxymod$explainProxyFailure(ChannelHandlerContext ctx, Throwable error, CallbackInfo ci) {
        if (error instanceof ProxyConnectException) {
            ProxyMod.LOGGER.warn("Connection through the proxy failed: {}", error.getMessage());
            // Connection.disconnect() drops the reason when the proxy has already closed the connection.
            if (disconnectionDetails == null) {
                disconnectionDetails = new DisconnectionDetails(Texts.of(ProxyFailure.of(error)));
            }
            ctx.close();
            ci.cancel();
        }
    }

    /**
     * A proxy can hang up before the game has registered who reports the error. The game would then mark the
     * disconnection as handled and stay on "Connecting..." forever, so wait for the next tick instead.
     */
    @Inject(method = "handleDisconnection", at = @At("HEAD"), cancellable = true)
    private void proxymod$waitForListener(CallbackInfo ci) {
        if (packetListener == null && disconnectListener == null) {
            ci.cancel();
        }
    }
}
