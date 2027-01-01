package com.autominer.mixin;

import com.autominer.AutoMinerEngine;
import net.minecraft.client.network.ClientPlayerInteractionManager;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.Direction;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

@Mixin({ClientPlayerInteractionManager.class})
public class InteractionManagerMixin {
   @Inject(
      method = {"attackBlock"},
      at = {@At("HEAD")},
      cancellable = true
   )
   private void autominer$onAttackBlock(BlockPos pos, Direction side, CallbackInfoReturnable<Boolean> cir) {
      if (AutoMinerEngine.refusesBreak(pos)) {
         cir.setReturnValue(false);
      }
   }
}
