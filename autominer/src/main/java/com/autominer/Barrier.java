package com.autominer;

import it.unimi.dsi.fastutil.longs.LongOpenHashSet;
import java.util.ArrayList;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.block.Block;
import net.minecraft.block.BlockState;
import net.minecraft.block.Blocks;
import net.minecraft.block.StainedGlassBlock;
import net.minecraft.block.StainedGlassPaneBlock;
import net.minecraft.registry.Registries;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.Direction;
import net.minecraft.world.World;
import net.minecraft.world.border.WorldBorder;

/**
 * Ściana na końcu sektora: bloki, których pod ziemią nie ma, ułożone w płaską ścianę, albo granica świata.
 * Bot pamięta, po której stronie ona stoi, nic przy niej nie kopie i trzyma się od niej z daleka.
 */
final class Barrier {
   private static final Direction[] SIDES = {Direction.NORTH, Direction.SOUTH, Direction.WEST, Direction.EAST};
   private static final int LOOK = 16;
   /** Jak daleko w bok od zauważonego miejsca ściana na pewno jeszcze stoi. */
   private static final int WIDE = 64;
   private static final long REMEMBER = 12000L;
   private static final List<Wall> WALLS = new ArrayList<>();
   /** Miejsca, w których było widać zwykły blok albo powietrze. Ściana z pakietów pojawia się dopiero z bliska. */
   private static final LongOpenHashSet PLAIN = new LongOpenHashSet();
   private static final Map<Block, Boolean> BUILT = new IdentityHashMap<>();
   private static long quietUntil = 0L;
   private static WorldBorder border = null;

   private Barrier() {
   }

   /** Ściana w stronę {@code dir}: {@code at} to odległość wzdłuż tej strony, {@code side} miejsce w poprzek. */
   private static final class Wall {
      final Direction dir;
      int at;
      int side;
      long until;

      Wall(Direction dir, int at, int side, long until) {
         this.dir = dir;
         this.at = at;
         this.side = side;
         this.until = until;
      }
   }

   static void reset() {
      WALLS.clear();
      PLAIN.clear();
      quietUntil = 0L;
      border = null;
   }

   private static int along(BlockPos pos, Direction dir) {
      return pos.getX() * dir.getOffsetX() + pos.getZ() * dir.getOffsetZ();
   }

   private static int across(BlockPos pos, Direction dir) {
      return dir.getAxis() == Direction.Axis.X ? pos.getZ() : pos.getX();
   }

   /** Zawsze znaczy barierę: takich bloków nie da się zniszczyć albo gracz sam je wskazał. */
   private static boolean isSolid(World world, BlockPos pos, Block block, AutoMinerConfig config) {
      if (block == Blocks.BEDROCK) {
         return world.getRegistryKey() == World.OVERWORLD ? pos.getY() > -58 : pos.getY() > 5 && pos.getY() < 122;
      }

      return block == Blocks.BARRIER || config.isBarrierBlock(block);
   }

   private static boolean isGlass(Block block) {
      return block instanceof StainedGlassBlock || block instanceof StainedGlassPaneBlock || block == Blocks.GLASS || block == Blocks.TINTED_GLASS;
   }

   /** Te bloki stawiają też gracze, więc liczy się tylko naprawdę duża ściana. */
   private static boolean isBuilt(Block block) {
      return BUILT.computeIfAbsent(block, Barrier::checkBuilt);
   }

   private static boolean checkBuilt(Block block) {
      if (isGlass(block) || block == Blocks.OBSIDIAN || block == Blocks.CRYING_OBSIDIAN) {
         return true;
      }

      String id = Registries.BLOCK.getId(block).getPath();
      return id.endsWith("_concrete") || id.endsWith("_wool");
   }

   /** Zwraca prawdę, gdy pojawiła się nowa ściana. */
   static boolean look(World world, BlockPos feet, AutoMinerConfig config, long tick) {
      border = world.getWorldBorder().contains(feet) ? world.getWorldBorder() : null;
      WALLS.removeIf(w -> w.until < tick || along(feet, w.dir) >= w.at);
      if (tick < quietUntil) {
         return false;
      }

      if (PLAIN.size() > 60000) {
         PLAIN.clear();
      }

      boolean fresh = false;
      BlockPos.Mutable pos = new BlockPos.Mutable();
      for (int dy = -2; dy <= 3; dy++) {
         for (int dx = -LOOK; dx <= LOOK; dx++) {
            for (int dz = -LOOK; dz <= LOOK; dz++) {
               pos.set(feet.getX() + dx, feet.getY() + dy, feet.getZ() + dz);
               BlockState state = world.getBlockState(pos);
               Block block = state.getBlock();
               boolean solid = !state.isAir() && isSolid(world, pos, block, config);
               if (!solid && (state.isAir() || !isBuilt(block))) {
                  PLAIN.add(pos.asLong());
               } else if (!isKnown(pos)) {
                  fresh |= check(world, feet, pos.toImmutable(), solid, isGlass(block), config, tick);
               }
            }
         }
      }

      int around = 0;
      for (Direction d : SIDES) {
         around += distance(feet, d) <= 12 ? 1 : 0;
      }

      if (around == 4) {
         // Bot stoi w zamkniętym pokoju, na przykład w czyjejś bazie, a nie przy granicy.
         WALLS.clear();
         quietUntil = tick + 1200L;
         return false;
      }

      return fresh;
   }

   private static boolean isKnown(BlockPos pos) {
      for (Wall w : WALLS) {
         if (along(pos, w.dir) >= w.at && Math.abs(across(pos, w.dir) - w.side) <= WIDE) {
            return true;
         }
      }

      return false;
   }

   private static boolean check(World world, BlockPos feet, BlockPos pos, boolean solid, boolean glass, AutoMinerConfig config, long tick) {
      Direction best = null;
      int bestCount = 0;
      boolean bestNew = false;
      for (Direction d : SIDES) {
         if (along(pos, d) <= along(feet, d)) {
            continue;
         }

         Direction right = d.rotateYClockwise();
         int count = 0;
         int appeared = 0;
         for (int u = -4; u <= 4; u++) {
            for (int v = -4; v <= 4; v++) {
               BlockPos p = pos.offset(right, u).up(v);
               Block b = world.getBlockState(p).getBlock();
               if (solid ? isSolid(world, p, b, config) : isBuilt(b)) {
                  count++;
                  if (PLAIN.contains(p.asLong())) {
                     appeared++;
                  }
               }
            }
         }

         if (count > bestCount || count == bestCount && best != null && along(pos, d) - along(feet, d) > along(pos, best) - along(feet, best)) {
            bestCount = count;
            best = d;
            bestNew = appeared >= 2;
         }
      }

      if (best == null || bestCount < (solid ? 9 : 45) && !((solid || glass) && bestNew)) {
         return false;
      }

      add(best, along(pos, best), across(pos, best), tick);
      return true;
   }

   private static void add(Direction dir, int at, int side, long tick) {
      for (Wall w : WALLS) {
         if (w.dir == dir && Math.abs(w.side - side) <= WIDE && Math.abs(w.at - at) <= 24) {
            w.at = Math.min(w.at, at);
            w.side = side;
            w.until = tick + REMEMBER;
            return;
         }
      }

      WALLS.add(new Wall(dir, at, side, tick + REMEMBER));
   }

   /** Ile kratek jest do ściany w tę stronę. */
   static int distance(BlockPos feet, Direction dir) {
      int best = Integer.MAX_VALUE;
      for (Wall w : WALLS) {
         if (w.dir == dir && Math.abs(across(feet, dir) - w.side) <= WIDE) {
            best = Math.min(best, w.at - along(feet, dir));
         }
      }

      if (border != null) {
         double edge = switch (dir) {
            case EAST -> border.getBoundEast() - feet.getX();
            case WEST -> feet.getX() + 1 - border.getBoundWest();
            case SOUTH -> border.getBoundSouth() - feet.getZ();
            default -> feet.getZ() + 1 - border.getBoundNorth();
         };
         // Poza granicą świata nie ma się od czego oddalać w tę stronę.
         if (edge > 0.0 && edge < best) {
            best = (int)edge;
         }
      }

      return best;
   }

   /** Strona, z której ściana jest najbliżej, jeśli stoi bliżej niż tyle kratek. */
   static Direction nearest(BlockPos feet, int range) {
      Direction best = null;
      int bestDist = range;
      for (Direction d : SIDES) {
         int dist = distance(feet, d);
         if (dist <= bestDist) {
            bestDist = dist;
            best = d;
         }
      }

      return best;
   }

   /** Czy to miejsce leży za ścianą albo bliżej niż {@code margin} kratek od niej. */
   static boolean isBeyond(BlockPos pos, int margin) {
      for (Wall w : WALLS) {
         if (along(pos, w.dir) > w.at - margin && Math.abs(across(pos, w.dir) - w.side) <= WIDE) {
            return true;
         }
      }

      return border != null && !(border.contains(pos.east(margin)) && border.contains(pos.west(margin)) && border.contains(pos.south(margin)) && border.contains(pos.north(margin)));
   }
}
