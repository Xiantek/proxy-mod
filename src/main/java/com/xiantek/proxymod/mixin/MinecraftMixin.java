package com.xiantek.proxymod.mixin;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.mojang.blaze3d.TracyFrameCapture;
import com.mojang.blaze3d.pipeline.RenderTarget;
import com.mojang.blaze3d.platform.Window;
import com.mojang.blaze3d.systems.CommandEncoder;
import com.mojang.blaze3d.textures.GpuTexture;
import com.xiantek.proxymod.LightMode;
import net.minecraft.client.DeltaTracker;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.GameRenderer;
import org.lwjgl.glfw.GLFW;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Leaves the last picture on the screen while the light mode skips a frame. */
@Mixin(Minecraft.class)
abstract class MinecraftMixin {
    @Unique
    private boolean proxymod$skipsFrame;

    @Inject(method = "runTick", at = @At("HEAD"))
    private void proxymod$decide(boolean advanceGameTime, CallbackInfo ci) {
        proxymod$skipsFrame = LightMode.skipsFrame((Minecraft) (Object) this);
    }

    @WrapWithCondition(method = "runTick", at = @At(value = "INVOKE",
            target = "Lcom/mojang/blaze3d/systems/CommandEncoder;clearColorAndDepthTextures(Lcom/mojang/blaze3d/textures/GpuTexture;ILcom/mojang/blaze3d/textures/GpuTexture;D)V"))
    private boolean proxymod$clear(CommandEncoder encoder, GpuTexture color, int clearColor, GpuTexture depth, double clearDepth) {
        return !proxymod$skipsFrame;
    }

    @WrapWithCondition(method = "runTick", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/renderer/GameRenderer;render(Lnet/minecraft/client/DeltaTracker;Z)V"))
    private boolean proxymod$render(GameRenderer renderer, DeltaTracker deltaTracker, boolean advanceGameTime) {
        return !proxymod$skipsFrame;
    }

    @WrapWithCondition(method = "runTick", at = @At(value = "INVOKE",
            target = "Lcom/mojang/blaze3d/pipeline/RenderTarget;blitToScreen()V"))
    private boolean proxymod$blit(RenderTarget target) {
        return !proxymod$skipsFrame;
    }

    @WrapOperation(method = "runTick", at = @At(value = "INVOKE",
            target = "Lcom/mojang/blaze3d/platform/Window;updateDisplay(Lcom/mojang/blaze3d/TracyFrameCapture;)V"))
    private void proxymod$updateDisplay(Window window, TracyFrameCapture capture, Operation<Void> original) {
        if (proxymod$skipsFrame) {
            // Still needed to notice clicks and the window coming back to the front.
            GLFW.glfwPollEvents();
        } else {
            original.call(window, capture);
        }
    }

    @ModifyExpressionValue(method = "runTick", at = @At(value = "INVOKE",
            target = "Lcom/mojang/blaze3d/platform/FramerateLimitTracker;getFramerateLimit()I"))
    private int proxymod$limitLoops(int limit) {
        return LightMode.inBackground((Minecraft) (Object) this) ? LightMode.BACKGROUND_LOOPS : limit;
    }
}
