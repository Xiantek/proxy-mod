package com.autominer;

import java.util.HashMap;
import java.util.Map;
import net.minecraft.block.Block;
import net.minecraft.block.BlockState;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.network.ClientPlayerEntity;
import net.minecraft.item.ItemStack;
import net.minecraft.registry.tag.ItemTags;
import net.minecraft.util.math.BlockPos;
import net.minecraft.world.World;

/**
 * Jak szybki jest kilof gracza. Od Efficiency 6 kamień pęka od razu, od 10 także łupek. Bot liczy z tego,
 * ile naprawdę trwa każda droga, więc z wolnym kilofem omija skałę, a z szybkim biegnie prosto przez nią.
 */
final class Pickaxe {
   /** Ile tików trwa jeden krok po wolnej drodze. Koszt drogi liczy się w krokach. */
   private static final double STEP_TICKS = 4.6;
   private static final int BEST_RANGE = 10;
   private static final Map<Block, Integer> TICKS = new HashMap<>();
   private static int level;
   private static long readAt = -100L;

   private Pickaxe() {
   }

   static int level() {
      return level;
   }

   /** Czyta kilof z paska co sekundę, bo gracz może go zmienić, a Haste skończyć się w każdej chwili. */
   static void update(ClientPlayerEntity player, long tick) {
      if (tick - readAt < 20L && tick >= readAt) {
         return;
      }

      readAt = tick;
      TICKS.clear();
      level = 0;
      for (int i = 0; i < 9; i++) {
         ItemStack st = player.getInventory().getStack(i);
         if (st.isIn(ItemTags.PICKAXES)) {
            level = Math.max(level, AutoMinerEngine.getEnchantLevel(st, "minecraft:efficiency"));
         }
      }
   }

   /** Ile tików zajmuje blok razem z przerwą, którą gra robi po każdym, co nie pękł od razu. */
   static int ticks(World world, BlockPos pos) {
      BlockState st = world.getBlockState(pos);
      Integer known = TICKS.get(st.getBlock());
      if (known != null) {
         return known;
      }

      ClientPlayerEntity player = MinecraftClient.getInstance().player;
      float delta = player == null || !player.getMainHandStack().isIn(ItemTags.PICKAXES) ? 0.15F : st.calcBlockBreakingDelta(player, world, pos);
      if (player != null && !player.isOnGround()) {
         delta *= 5.0F;
      }

      int ticks = delta >= 0.999F ? 1 : delta <= 0.001F ? 200 : (int)Math.ceil(1.0F / delta) + 6;
      TICKS.put(st.getBlock(), ticks);
      return ticks;
   }

   static double cost(World world, BlockPos pos) {
      return cost(ticks(world, pos));
   }

   static double cost(int ticks) {
      return ticks / STEP_TICKS * 0.65;
   }

   static boolean isInstant(World world, BlockPos pos) {
      return ticks(world, pos) == 1;
   }

   /** Z jak daleka opłaca się skręcić po rudę. */
   static int range(AutoMinerConfig config) {
      if (!config.autoRange) {
         return config.oreScanRadius;
      }

      // Przejście tunelem do następnej żyły trwa dłużej niż skręt po tę, którą już widać.
      return BEST_RANGE;
   }

   static String describe() {
      return level >= 10 ? "łupek i kamień od razu" : level >= 6 ? "kamień od razu" : "najszybciej, jak pozwala gra";
   }

}
