package com.autominer;

import net.minecraft.block.BlockState;
import net.minecraft.block.FallingBlock;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.network.ClientPlayerEntity;
import net.minecraft.client.world.ClientWorld;
import net.minecraft.util.Hand;
import net.minecraft.util.hit.BlockHitResult;
import net.minecraft.util.hit.HitResult;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.Direction;
import net.minecraft.util.math.MathHelper;
import net.minecraft.util.math.Vec3d;

/**
 * Most nad przepaścią, wodą albo lawą. Bot idzie tyłem, kuca na krawędzi i dostawia kamień do kamienia,
 * a kamera przez cały czas patrzy w to samo miejsce.
 */
final class Bridge {
   private static final int LONGEST = 24;
   /** Ostatni blok podłogi, na którym można stać. null: most nie jest budowany. */
   private static BlockPos floor;
   private static Direction dir;
   private static int left;
   private static int stalled;
   private static long restUntil;
   private static long nextPlace;

   private Bridge() {
   }

   static void reset() {
      floor = null;
      stalled = 0;
      restUntil = 0L;
   }

   static boolean isBuilding() {
      return floor != null;
   }

   /** Ile bloków brakuje do następnej podłogi. 0: nie da się albo nie trzeba. */
   static int gap(ClientWorld world, BlockPos feet, Direction d) {
      BlockPos cell = feet;
      for (int i = 1; i <= LONGEST + 1; i++) {
         cell = cell.offset(d);
         if (!isOpen(world, cell) || !isOpen(world, cell.up())) {
            // Ściana po drugiej stronie też jest dobrym końcem mostu.
            return i > 1 && AutoMinerEngine.isSafeToBreak(world, cell, AutoMinerClient.getConfig()) ? i - 1 : 0;
         }

         if (nearFluid(world, cell) || nearFluid(world, cell.up())) {
            return 0;
         }

         if (!world.getBlockState(cell.down()).isReplaceable()) {
            return i - 1;
         }
      }

      return 0;
   }

   static boolean start(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, BlockPos feet, Direction d, int longest, long tick) {
      if (tick < restUntil || !player.isOnGround() || !world.getBlockState(feet.down()).isFullCube(world, feet.down())) {
         return false;
      }

      int need = gap(world, feet, d);
      if (need == 0 || need > longest || MobGuard.countBlocks(player) < need + 2) {
         return false;
      }

      floor = feet.down().toImmutable();
      dir = d;
      left = need;
      stalled = 0;
      return true;
   }

   /** true: ten tik należy do budowania. */
   static boolean tick(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, long tick) {
      if (floor == null) {
         return false;
      }

      BlockPos next = floor.offset(dir);
      // Świeżo położony blok serwer może jeszcze cofnąć, więc pod nogami musi być coś pewnego.
      if (player.getY() < floor.getY() + 0.9 || !player.isOnGround() && player.getVelocity().y < -0.2) {
         return stop(client, tick, 100L);
      }

      AutoMinerEngine.beginBridge(client, "buduję most, zostało " + left);
      double ahead = (player.getX() - floor.getX() - 0.5) * dir.getOffsetX() + (player.getZ() - floor.getZ() - 0.5) * dir.getOffsetZ();
      if (!world.getBlockState(next).isReplaceable()) {
         boolean over = !isOpen(world, next.up()) || !isOpen(world, next.up(2)) || !world.getBlockState(next.offset(dir)).isReplaceable();
         if (left <= 1 && ahead > 0.75 || over && ahead > 0.6) {
            return stop(client, tick, 0L);
         }

         if (ahead > 0.6) {
            floor = next.toImmutable();
            left = Math.max(1, left - 1);
            stalled = 0;
         }
      } else if (++stalled > 70) {
         return stop(client, tick, 200L);
      }

      float back = dir.getOpposite().getPositiveHorizontalDegrees();
      AutoMinerEngine.aimAngles(back, 80.5F, 14.0F, 420.0F);
      double side = dir.getAxis() == Direction.Axis.X ? floor.getZ() + 0.5 - player.getZ() : floor.getX() + 0.5 - player.getX();
      boolean ready = world.getBlockState(next).isReplaceable();
      if (ready && ahead > 0.76) {
         AutoMinerEngine.releaseMovementKeys(client);
      } else {
         double x = dir.getAxis() == Direction.Axis.X ? player.getX() + dir.getOffsetX() * 0.5 : floor.getX() + 0.5;
         double z = dir.getAxis() == Direction.Axis.Z ? player.getZ() + dir.getOffsetZ() * 0.5 : floor.getZ() + 0.5;
         if (Math.abs(side) < 0.12) {
            x = player.getX() + dir.getOffsetX();
            z = player.getZ() + dir.getOffsetZ();
         }

         AutoMinerEngine.steerTo(client, player, x, z, false);
      }

      // Kucanie trzyma postać na krawędzi.
      client.options.sneakKey.setPressed(true);
      if (ready && tick >= nextPlace && MobGuard.holdBlocks(client, player)) {
         Vec3d eye = player.getEyePos();
         BlockHitResult hit = MobGuard.ray(world, player, eye, eye.add(player.getRotationVec(1.0F).multiply(4.4)));
         float turned = Math.abs(MathHelper.wrapDegrees(back - player.getYaw()));
         if (hit.getType() == HitResult.Type.BLOCK && hit.getBlockPos().equals(floor) && hit.getSide() == dir && turned < 12.0F) {
            client.interactionManager.interactBlock(player, Hand.MAIN_HAND, hit);
            player.swingHand(Hand.MAIN_HAND);
            nextPlace = tick + 4L;
         }
      }

      return true;
   }

   private static boolean stop(MinecraftClient client, long tick, long rest) {
      floor = null;
      restUntil = tick + rest;
      AutoMinerEngine.releaseMovementKeys(client);
      return false;
   }

   private static boolean isOpen(ClientWorld world, BlockPos pos) {
      BlockState st = world.getBlockState(pos);
      return st.isReplaceable() && st.getFluidState().isEmpty();
   }

   private static boolean nearFluid(ClientWorld world, BlockPos pos) {
      if (world.getBlockState(pos.up()).getBlock() instanceof FallingBlock) {
         return true;
      }

      for (Direction d : Direction.values()) {
         if (d != Direction.DOWN && !world.getBlockState(pos.offset(d)).getFluidState().isEmpty()) {
            return true;
         }
      }

      return false;
   }
}
