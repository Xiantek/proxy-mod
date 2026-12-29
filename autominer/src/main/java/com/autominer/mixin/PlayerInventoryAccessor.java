package com.autominer.mixin;

import net.minecraft.entity.player.PlayerInventory;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

@Mixin({PlayerInventory.class})
public interface PlayerInventoryAccessor {
   @Accessor("selectedSlot")
   int autominer$getSelectedSlot();

   @Accessor("selectedSlot")
   void autominer$setSelectedSlot(int var1);
}
