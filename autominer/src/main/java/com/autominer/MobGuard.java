package com.autominer;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.ingame.HandledScreen;
import net.minecraft.client.network.ClientPlayNetworkHandler;
import net.minecraft.client.network.ClientPlayerEntity;
import net.minecraft.client.network.PlayerListEntry;
import net.minecraft.client.world.ClientWorld;
import net.minecraft.entity.Entity;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.TntEntity;
import net.minecraft.entity.ai.RangedAttackMob;
import net.minecraft.entity.mob.BlazeEntity;
import net.minecraft.entity.mob.CreeperEntity;
import net.minecraft.entity.mob.EndermanEntity;
import net.minecraft.entity.mob.PhantomEntity;
import net.minecraft.entity.mob.SpiderEntity;
import net.minecraft.entity.mob.MobEntity;
import net.minecraft.entity.mob.Monster;
import net.minecraft.entity.mob.PiglinEntity;
import net.minecraft.entity.mob.WardenEntity;
import net.minecraft.entity.mob.ZombifiedPiglinEntity;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.item.Items;
import net.minecraft.registry.tag.ItemTags;
import net.minecraft.screen.slot.SlotActionType;
import net.minecraft.util.Hand;
import net.minecraft.util.hit.BlockHitResult;
import net.minecraft.util.hit.HitResult;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.Box;
import net.minecraft.util.math.Direction;
import net.minecraft.util.math.MathHelper;
import net.minecraft.util.math.Vec3d;
import net.minecraft.world.RaycastContext;

/**
 * Obrona przed mobami. Ma pierwszeństwo przed kopaniem: groźnego moba trzyma na dystans i zabija,
 * a przed wybuchem ucieka. Spokojne zwierzęta pomija.
 */
final class MobGuard {
   private record Threat(Entity entity, double dist, boolean visible) {
   }

   private static final double SEE_RANGE = 16.0;
   private static final List<Vec3d> HIDDEN_CREEPERS = new ArrayList<>();
   /** Łucznicy za ścianą. Omijani tylko wtedy, gdy gracz jest ranny. */
   private static final List<Vec3d> HIDDEN_ARCHERS = new ArrayList<>();
   private static final Map<Integer, Long> IGNORED_UNTIL = new HashMap<>();
   private static final Map<Integer, Integer> UNREACHABLE = new HashMap<>();
   private static int targetId = -1;
   private static int targetTicks = 0;
   private static int waitTicks = 0;
   /** Creepery, które widać, ale nie mają jak podejść, np. w dole. Bot pracuje dalej i nie wchodzi im w zasięg. */
   private static final List<Vec3d> STRANDED_CREEPERS = new ArrayList<>();
   private static final Map<Integer, Boolean> CAN_REACH = new HashMap<>();
   private static final Map<Integer, Long> REACH_CHECKED = new HashMap<>();
   private static final Map<Integer, Long> LAST_SEEN = new HashMap<>();
   private static long lastProgress = 0L;
   private static long lastTarget = -100L;
   private static long lastHit = 0L;
   private static double closest = 0.0;
   private static Vec3d progressPos = Vec3d.ZERO;
   private static final Map<Integer, Double> IGNORED_AT = new HashMap<>();
   private static long nextPlaceTick = 0L;
   private static boolean awayIsSafe = false;
   private static final Set<Item> FILLER = Set.of(
      Items.COBBLESTONE,
      Items.COBBLED_DEEPSLATE,
      Items.STONE,
      Items.DEEPSLATE,
      Items.TUFF,
      Items.GRANITE,
      Items.DIORITE,
      Items.ANDESITE,
      Items.DIRT,
      Items.NETHERRACK,
      Items.BLACKSTONE,
      Items.BASALT,
      Items.CALCITE
   );

   private static final float HURT = 15.0F;

   private MobGuard() {
   }

   static void reset() {
      HIDDEN_CREEPERS.clear();
      HIDDEN_ARCHERS.clear();
      IGNORED_UNTIL.clear();
      IGNORED_AT.clear();
      UNREACHABLE.clear();
      CAN_REACH.clear();
      REACH_CHECKED.clear();
      LAST_SEEN.clear();
      STRANDED_CREEPERS.clear();
      targetId = -1;
      targetTicks = 0;
      waitTicks = 0;
      nextPlaceTick = 0L;
   }

   /** Ściany, za którą stoi creeper, nie wolno przebijać. */
   static boolean isCreeperBehind(BlockPos pos) {
      for (Vec3d c : HIDDEN_CREEPERS) {
         if (c.squaredDistanceTo(Vec3d.ofCenter(pos)) < 12.25 && !leadsAway(c, pos)) {
            return true;
         }
      }

      for (Vec3d a : HIDDEN_ARCHERS) {
         if (a.squaredDistanceTo(Vec3d.ofCenter(pos)) < 49.0) {
            return true;
         }
      }

      return false;
   }

   /** true: ten tik należy do obrony i kopanie czeka. */
   static boolean handle(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config, long tick) {
      HIDDEN_CREEPERS.clear();
      HIDDEN_ARCHERS.clear();
      STRANDED_CREEPERS.clear();
      if (!config.mobGuard || !player.isAlive()) {
         return false;
      }

      List<Threat> threats = new ArrayList<>();
      for (Entity e : world.getOtherEntities(player, player.getBoundingBox().expand(SEE_RANGE), MobGuard::isThreat)) {
         boolean visible = player.canSee(e);
         double dist = Math.sqrt(player.squaredDistanceTo(e));
         if (e instanceof CreeperEntity && !visible) {
            HIDDEN_CREEPERS.add(new Vec3d(e.getX(), e.getY() + 0.85, e.getZ()));
         } else if (!visible && isArcher(e) && player.getHealth() < HURT) {
            HIDDEN_ARCHERS.add(new Vec3d(e.getX(), e.getY() + 0.85, e.getZ()));
         }

         if (e instanceof CreeperEntity) {
            if (visible) {
               LAST_SEEN.put(e.getId(), tick);
            }

            boolean reach = canReach(world, player, e, tick);
            if (!visible || !reach || IGNORED_UNTIL.getOrDefault(e.getId(), 0L) > tick) {
               STRANDED_CREEPERS.add(new Vec3d(e.getX(), e.getY(), e.getZ()));
            }

            boolean hissing = fuseLeft(e) < Double.MAX_VALUE && dist < 7.0;
            if (!visible && (hissing || reach && dist < 6.0 && tick - LAST_SEEN.getOrDefault(e.getId(), -1000L) < 25L)) {
               // Schował się za rogiem, ale zaraz wyjdzie. Gdy syczy za ścianą, nie wolno jej teraz rozkopać.
               threats.add(new Threat(e, dist, false));
            }
         }

         if (visible) {
            if (e instanceof WardenEntity) {
               AutoMinerEngine.disconnectNow(client, "[AutoMiner] Warden w pobliżu, wychodzę");
               return true;
            }

            threats.add(new Threat(e, dist, true));
         }
      }

      Threat target = null;
      for (Threat t : threats) {
         if (mustReact(world, player, t, tick) && (target == null || priority(t) < priority(target))) {
            target = t;
         }
      }

      if (target == null) {
         targetId = -1;
         return false;
      }

      Entity foe = target.entity;
      if (foe.getId() != targetId) {
         targetId = foe.getId();
         targetTicks = 0;
         waitTicks = 0;
         // Przeskakiwanie wzroku między mobami to nie postęp, więc zegar biegnie dalej. Każdy creeper liczy się osobno.
         if (tick - lastTarget > 20L || foe instanceof CreeperEntity) {
            lastProgress = tick;
            lastHit = tick;
         }

         closest = target.dist;
         progressPos = new Vec3d(foe.getX(), foe.getY(), foe.getZ());
      }

      lastTarget = tick;
      targetTicks++;
      if (client.currentScreen instanceof HandledScreen) {
         player.closeHandledScreen();
      }

      AutoMinerEngine.beginDefense(client, foe.getType().getName().getString());
      double fuse = fuseLeft(foe);
      boolean exploding = fuse < Double.MAX_VALUE;
      // Ping liczy się raz (tam i z powrotem). Większy zapas wyrzucał z gry, choć bot zdążyłby odejść.
      if (exploding && target.visible && fuse <= 10.0 + pingTicks(player) && blastDamage(player, foe, target.dist) > player.getHealth() - minHealthAfterBlast(config)) {
         AutoMinerEngine.disconnectNow(client, "[AutoMiner] Wybuch tuż obok, nie było gdzie uciec");
         return true;
      }

      boolean explosive = foe instanceof CreeperEntity || foe instanceof TntEntity;
      BlockPos away = findStep(player, world, config, threats, null, exploding);
      if (explosive && target.dist < 7.5 && !(away != null && awayIsSafe) && seal(client, player, world, foe, tick)) {
         return true;
      }

      // Mob, który zachodzi od tyłu tunelem: odgrodzić się i kopać dalej. Z przodu trzeba walczyć, bo tam prowadzi droga.
      if (!explosive && target.dist > 2.0 && AutoMinerEngine.isBehindTunnel(player, foe) && seal(client, player, world, foe, tick)) {
         return true;
      }

      // Ranny nie wygra z łucznikiem: zasłania tunel i wraca, gdy odzyska zdrowie.
      if (isArcher(foe) && target.dist > 3.0 && player.getHealth() < HURT && seal(client, player, world, foe, tick)) {
         return true;
      }

      Vec3d center = foe.getBoundingBox().getCenter();
      double aimY = MathHelper.clamp(player.getEyeY(), foe.getBoundingBox().minY + 0.1, foe.getBoundingBox().maxY - 0.15);
      AutoMinerEngine.aimToward(player, new Vec3d(center.x, aimY, center.z), 24.0F, 720.0F);
      boolean canFight = !(foe instanceof TntEntity);
      boolean hit = canFight && target.visible && tryHit(client, player, foe);
      boolean foeMoves = canReach(world, player, foe, tick) && foe.squaredDistanceTo(progressPos) > 1.0;
      if (hit || exploding) {
         lastHit = tick;
      }

      if (hit || exploding || foeMoves && tick - lastHit < (foe instanceof CreeperEntity ? 40L : 160L) || target.dist < closest - 0.4) {
         lastProgress = tick;
         progressPos = new Vec3d(foe.getX(), foe.getY(), foe.getZ());
         closest = Math.min(closest, target.dist);
      }

      long idle = tick - lastProgress;
      boolean hunting = foe instanceof CreeperEntity && canReach(world, player, foe, tick);
      if (hunting && idle > 30L && idle < 50L && target.dist < 6.0 && seal(client, player, world, foe, tick)) {
         return true;
      }

      // Creeper, który krąży z daleka i nie podchodzi, nie może zatrzymać kopania na długo.
      if (idle > (hunting ? (target.dist > 4.5 ? 30L : 120L) : (isArcher(foe) ? 80L : 30L))) {
         // Stoją i patrzą na siebie, więc bot wraca do pracy. Gdy mob podejdzie albo creeper zacznie syczeć, i tak zareaguje.
         for (Threat t : threats) {
            if (t.entity == foe || t.dist > 2.8 && !isArcher(t.entity) && !(t.entity instanceof CreeperEntity) && !(t.entity instanceof TntEntity)) {
               IGNORED_UNTIL.put(t.entity.getId(), tick + 100L);
               IGNORED_AT.put(t.entity.getId(), t.dist);
            }
         }

         targetId = -1;
         return false;
      }

      double keep = foe instanceof CreeperEntity ? 3.2 : 2.4;
      if (exploding || target.dist < keep) {
         waitTicks = 0;
         step(client, player, away);
         return true;
      }

      // Strzelający stoi daleko, więc trzeba podejść. Reszta przychodzi sama.
      boolean ranged = isArcher(foe);
      if (hit) {
         waitTicks = 0;
         UNREACHABLE.remove(foe.getId());
      }

      waitTicks++;
      boolean comeCloser = target.dist > 3.0 && (ranged || waitTicks > 30 && !(foe instanceof CreeperEntity));
      BlockPos closer = comeCloser ? findStep(player, world, config, threats, foe, false) : null;
      step(client, player, closer);
      // Do strzelającego biegiem: idąc, dostaje się kilka strzał więcej.
      client.options.sprintKey.setPressed(ranged && closer != null && client.options.forwardKey.isPressed() && player.getHungerManager().getFoodLevel() > 6);
      if (closer == null) {
         if (waitTicks > (comeCloser ? 8 : 80)) {
            // Nie ma dojścia. Chwila kopania zwykle je otwiera, więc odpuszcza na dłużej dopiero po kilku próbach.
            int tries = UNREACHABLE.merge(foe.getId(), 1, Integer::sum);
            IGNORED_UNTIL.put(foe.getId(), tick + (tries <= 5 ? 15L : 200L));
            waitTicks = 0;
         }
      }

      if (targetTicks > 600) {
         // Mob, którego nie da się zabić, np. ozdoba serwera.
         IGNORED_UNTIL.put(foe.getId(), tick + 1200L);
         IGNORED_AT.remove(foe.getId());
      }

      return true;
   }

   private static boolean isArcher(Entity e) {
      return e instanceof RangedAttackMob || e instanceof BlazeEntity;
   }

   private static boolean isThreat(Entity e) {
      if (!e.isAlive() || e.isSpectator()) {
         return false;
      } else if (e instanceof TntEntity) {
         return true;
      } else if (!(e instanceof MobEntity mob)) {
         return false;
      } else if (e instanceof EndermanEntity enderman) {
         return enderman.isAngry();
      } else if (e instanceof ZombifiedPiglinEntity || e instanceof PiglinEntity) {
         // Zaczepione zawołałyby całe stado.
         return mob.isAttacking();
      } else {
         return e instanceof Monster || mob.isAttacking();
      }
   }

   private static boolean mustReact(ClientWorld world, ClientPlayerEntity player, Threat t, long tick) {
      if (t.entity instanceof TntEntity) {
         return t.dist < 9.0;
      }

      if (fuseLeft(t.entity) < Double.MAX_VALUE) {
         return t.dist < 8.0;
      }

      boolean ignored = IGNORED_UNTIL.getOrDefault(t.entity.getId(), 0L) > tick;
      if (ignored) {
         // Mob, który jednak podchodzi, znowu się liczy.
         return IGNORED_AT.containsKey(t.entity.getId())
            && t.dist < Math.min(t.entity instanceof CreeperEntity ? 5.5 : 4.5, IGNORED_AT.get(t.entity.getId()) - 0.7)
            && canReach(world, player, t.entity, tick);
      }

      // Mob w dole albo za przepaścią nie podejdzie, więc nie ma na co czekać.
      if (!isArcher(t.entity) && !canReach(world, player, t.entity, tick)) {
         return t.dist < (t.entity.getId() == targetId ? 3.8 : 3.2);
      }

      boolean shooting = (t.entity instanceof RangedAttackMob || t.entity instanceof BlazeEntity) && ((MobEntity)t.entity).isAttacking();
      return t.dist < (shooting ? 14.0 : 8.0);
   }

   /** Miejsce dalej od creepera niż gracz. Odejść wolno zawsze, inaczej bot utknąłby obok niego. */
   private static boolean leadsAway(Vec3d creeper, BlockPos pos) {
      ClientPlayerEntity player = MinecraftClient.getInstance().player;
      if (player == null) {
         return false;
      }

      BlockPos feet = player.getBlockPos();
      double there = Math.hypot(pos.getX() + 0.5 - creeper.x, pos.getZ() + 0.5 - creeper.z);
      double here = Math.hypot(feet.getX() + 0.5 - creeper.x, feet.getZ() + 0.5 - creeper.z);
      return pos.getY() >= feet.getY() && there > here + 0.1;
   }

   /** Pozycja gracza zbyt blisko creepera, który stoi niżej albo nie ma jak podejść. */
   static boolean isCreeperNear(BlockPos feet) {
      for (Vec3d c : STRANDED_CREEPERS) {
         if (c.squaredDistanceTo(feet.getX() + 0.5, feet.getY(), feet.getZ() + 0.5) < 9.6 && !leadsAway(c, feet)) {
            return true;
         }
      }

      return false;
   }

   /** Czy mob dojdzie na tyle blisko, żeby zaszkodzić. Wchodzi na jeden blok, w dół zeskakuje. */
   private static boolean canReach(ClientWorld world, ClientPlayerEntity player, Entity e, long tick) {
      int id = e.getId();
      if (REACH_CHECKED.getOrDefault(id, -100L) + 8L > tick) {
         return CAN_REACH.getOrDefault(id, true);
      }

      if (e instanceof SpiderEntity || e instanceof EndermanEntity || e instanceof PhantomEntity || e.hasNoGravity() || e.isTouchingWater()) {
         return true;
      }

      double near = e instanceof CreeperEntity ? 2.9 : 1.9;
      BlockPos start = e.getBlockPos();
      ArrayDeque<BlockPos> queue = new ArrayDeque<>();
      Set<BlockPos> seen = new HashSet<>();
      queue.add(start);
      seen.add(start);
      boolean reach = !e.isOnGround();
      while (!reach && !queue.isEmpty()) {
         BlockPos cur = queue.poll();
         // Sprawdza też, że droga nie jest zbyt długa: wtedy lepiej uważać.
         if (seen.size() > 400 || player.squaredDistanceTo(cur.getX() + 0.5, cur.getY(), cur.getZ() + 0.5) < near * near) {
            reach = true;
            break;
         }

         for (Direction dir : Direction.Type.HORIZONTAL) {
            for (int dy : new int[]{1, 0, -1, -2, -3}) {
               BlockPos next = cur.offset(dir).up(dy);
               if (!seen.contains(next) && isOpen(world, next) && isOpen(world, next.up()) && !isOpen(world, next.down()) && (dy <= 0 || isOpen(world, cur.up(2)))) {
                  seen.add(next);
                  queue.add(next);
                  break;
               }
            }
         }
      }

      REACH_CHECKED.put(id, tick);
      CAN_REACH.put(id, reach);
      return reach;
   }

   private static boolean isOpen(ClientWorld world, BlockPos pos) {
      return world.getBlockState(pos).getCollisionShape(world, pos).isEmpty();
   }

   private static double priority(Threat t) {
      return t.dist - (fuseLeft(t.entity) < Double.MAX_VALUE ? 100.0 : (t.entity instanceof CreeperEntity ? 4.0 : 0.0));
   }

   /** Ile tików do wybuchu. MAX_VALUE: nic nie tyka. */
   private static double fuseLeft(Entity e) {
      if (e instanceof TntEntity tnt) {
         return tnt.getFuse();
      } else {
         return e instanceof CreeperEntity c && (c.getFuseSpeed() > 0 || c.isIgnited()) ? (1.0 - c.getLerpedFuseTime(1.0F)) * 28.0 : Double.MAX_VALUE;
      }
   }

   private static double pingTicks(ClientPlayerEntity player) {
      ClientPlayNetworkHandler net = MinecraftClient.getInstance().getNetworkHandler();
      PlayerListEntry self = net == null ? null : net.getPlayerListEntry(player.getUuid());
      return self == null ? 2.0 : MathHelper.clamp(self.getLatency() / 50.0, 0.0, 8.0);
   }

   /** Najgorszy przypadek: poziom trudny, bez osłony. */
   private static double blastDamage(ClientPlayerEntity player, Entity e, double dist) {
      double reach = e instanceof TntEntity ? 8.0 : (((CreeperEntity)e).isCharged() ? 12.0 : 6.0);
      if (dist >= reach) {
         return 0.0;
      }

      double impact = 1.0 - dist / reach;
      double damage = ((impact * impact + impact) / 2.0 * 7.0 * reach + 1.0) * 1.5;
      double armor = Math.max(player.getArmor() / 5.0, player.getArmor() - damage / 2.0);
      return damage * (1.0 - Math.min(20.0, armor) / 25.0);
   }

   private static boolean tryHit(MinecraftClient client, ClientPlayerEntity player, Entity foe) {
      int slot = weaponSlot(player);
      if (slot != player.getInventory().getSelectedSlot()) {
         AutoMinerEngine.setSelectedSlot(client, player, slot);
         return false;
      }

      Vec3d eye = player.getEyePos();
      Vec3d end = eye.add(player.getRotationVec(1.0F).multiply(player.getEntityInteractionRange()));
      if (client.interactionManager == null
         || player.getAttackCooldownProgress(0.5F) < 0.95F
         || !foe.getBoundingBox().contains(eye) && foe.getBoundingBox().raycast(eye, end).isEmpty()) {
         return false;
      }

      client.interactionManager.attackEntity(player, foe);
      player.swingHand(Hand.MAIN_HAND);
      return true;
   }

   private static int weaponSlot(ClientPlayerEntity player) {
      int best = player.getInventory().getSelectedSlot();
      int bestScore = -1;
      for (int i = 0; i < 9; i++) {
         ItemStack st = player.getInventory().getStack(i);
         int score = st.isIn(ItemTags.SWORDS) ? 3 : (st.isIn(ItemTags.AXES) ? 2 : (st.isIn(ItemTags.PICKAXES) ? 1 : -1));
         if (score > bestScore && (!st.isDamageable() || st.getMaxDamage() - st.getDamage() > 3)) {
            bestScore = score;
            best = i;
         }
      }

      return best;
   }

   /**
    * Krok po wolnej, bezpiecznej drodze, bez kopania. Z celem: do niego. Bez celu: jak najdalej od mobów,
    * a przy wybuchu najchętniej za róg.
    */
   private static BlockPos findStep(
      ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config, List<Threat> threats, Entity goal, boolean exploding
   ) {
      BlockPos start = player.getBlockPos();
      Map<BlockPos, BlockPos> parent = new HashMap<>();
      Map<BlockPos, Integer> depth = new HashMap<>();
      ArrayDeque<BlockPos> queue = new ArrayDeque<>();
      parent.put(start, null);
      depth.put(start, 0);
      queue.add(start);
      double startDist = nearest(threats, start);
      BlockPos best = null;
      double bestScore = goal != null ? -Double.MAX_VALUE : score(world, player, threats, start, 0, exploding) + 0.3;

      while (!queue.isEmpty() && parent.size() < 220) {
         BlockPos cur = queue.poll();
         int d = depth.get(cur);
         if (d > 0) {
            if (goal != null) {
               if (distance(goal, cur) <= 2.6) {
                  best = cur;
                  break;
               }
            } else {
               double score = score(world, player, threats, cur, d, exploding);
               if (score > bestScore) {
                  bestScore = score;
                  best = cur;
               }
            }
         }

         if (d >= (goal != null ? 18 : 12)) {
            continue;
         }

         for (Direction dir : Direction.Type.HORIZONTAL) {
            for (int dy : new int[]{0, 1, -1, -2}) {
               BlockPos next = cur.offset(dir).up(dy);
               if (!parent.containsKey(next)
                  && (goal != null || nearest(threats, next) > Math.min(startDist, 3.0) - 0.4)
                  && AutoMinerEngine.canStepBetween(world, cur, next, config)
                  && AutoMinerEngine.countBlocksToBreakForStep(world, cur, next) == 0) {
                  parent.put(next, cur);
                  depth.put(next, d + 1);
                  queue.add(next);
                  break;
               }
            }
         }
      }

      if (best == null) {
         return null;
      }

      if (goal == null) {
         awayIsSafe = nearest(threats, best) >= 7.0 || hiddenFrom(world, player, threats.get(0).entity, best);
      }

      BlockPos step = best;
      while (!start.equals(parent.get(step))) {
         step = parent.get(step);
      }

      return step;
   }

   private static void step(MinecraftClient client, ClientPlayerEntity player, BlockPos step) {
      if (step == null) {
         AutoMinerEngine.releaseMovementKeys(client);
      } else {
         AutoMinerEngine.steerTo(client, player, step.getX() + 0.5, step.getZ() + 0.5, false);
         client.options.jumpKey.setPressed(step.getY() > player.getBlockPos().getY() && (player.isOnGround() || player.isTouchingWater()));
      }
   }

   private static double minHealthAfterBlast(AutoMinerConfig config) {
      return Math.max(6.0, config.disconnectOnLowHealth ? config.minHealthHearts * 2.0 : 0.0) + 1.0;
   }

   /**
    * Stawia blok między graczem a tym, co wybucha. Creeper, który nie widzi gracza, przestaje syczeć.
    * false: nie ma bloków albo miejsca.
    */
   private static boolean seal(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, Entity foe, long tick) {
      Vec3d eye = player.getEyePos();
      Vec3d line = foe.getEyePos().subtract(eye);
      Vec3d dir = line.normalize();
      BlockPos cell = null;
      double bestScore = -Double.MAX_VALUE;
      for (double t = 0.6; t < Math.min(line.length() - 0.5, 3.4); t += 0.2) {
         BlockPos c = BlockPos.ofFloored(eye.add(dir.multiply(t)));
         boolean tunnel = foe instanceof CreeperEntity || foe instanceof TntEntity || isTunnel(world, c);
         BlockHitResult wall = tunnel && isFree(world, player, c) ? findWall(world, player, c) : null;
         if (wall != null) {
            // Liczy się czas: najlepsza jest ściana, do której kamera ma najbliżej.
            double score = player.getRotationVec(1.0F).dotProduct(wall.getPos().subtract(eye).normalize()) - t * 0.15;
            if (score > bestScore) {
               bestScore = score;
               cell = c;
            }
         }
      }

      return cell != null && fill(client, player, world, cell, tick);
   }

   private static boolean isFree(ClientWorld world, ClientPlayerEntity player, BlockPos cell) {
      Box box = new Box(cell);
      return world.getBlockState(cell).isReplaceable()
         && !box.intersects(player.getBoundingBox())
         && world.getOtherEntities(player, box, e -> e instanceof LivingEntity || e instanceof TntEntity).isEmpty();
   }

   /** Ściana, do której da się przyłożyć blok w tej kratce. Wybiera tę, do której kamera ma najbliżej. */
   private static BlockHitResult findWall(ClientWorld world, ClientPlayerEntity player, BlockPos cell) {
      Vec3d eye = player.getEyePos();
      Vec3d look = player.getRotationVec(1.0F);
      BlockHitResult best = null;
      double bestDot = -2.0;
      for (Direction d : Direction.values()) {
         BlockPos wall = cell.offset(d);
         Direction side = d.getOpposite();
         Vec3d point = Vec3d.ofCenter(cell).add(d.getOffsetX() * 0.5, d.getOffsetY() * 0.5, d.getOffsetZ() * 0.5);
         if (eye.distanceTo(point) > 4.3 || !world.getBlockState(wall).isSideSolidFullSquare(world, wall, side)) {
            continue;
         }

         BlockHitResult seen = ray(world, player, eye, point.add(d.getOffsetX() * 0.05, d.getOffsetY() * 0.05, d.getOffsetZ() * 0.05));
         double dot = look.dotProduct(point.subtract(eye).normalize());
         if (seen.getType() == HitResult.Type.BLOCK && seen.getBlockPos().equals(wall) && seen.getSide() == side && dot > bestDot) {
            bestDot = dot;
            best = new BlockHitResult(point, side, wall, false);
         }
      }

      return best;
   }

   /** Stawia blok w tej kratce. true: celuje albo właśnie postawił. false: nie da się. */
   static boolean fill(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, BlockPos cell, long tick) {
      BlockHitResult wall = isFree(world, player, cell) ? findWall(world, player, cell) : null;
      if (wall == null || !holdBlocks(client, player)) {
         return false;
      }

      Vec3d eye = player.getEyePos();
      AutoMinerEngine.releaseMovementKeys(client);
      AutoMinerEngine.aimToward(player, wall.getPos(), 32.0F, 1000.0F);
      BlockHitResult aimed = ray(world, player, eye, eye.add(player.getRotationVec(1.0F).multiply(4.4)));
      if (tick >= nextPlaceTick && aimed.getType() == HitResult.Type.BLOCK && aimed.getBlockPos().equals(wall.getBlockPos()) && aimed.getSide() == wall.getSide()) {
         client.interactionManager.interactBlock(player, Hand.MAIN_HAND, aimed);
         player.swingHand(Hand.MAIN_HAND);
         nextPlaceTick = tick + 5L;
      }

      return true;
   }

   private static boolean isTunnel(ClientWorld world, BlockPos cell) {
      return isWall(world, cell.up())
         && (isWall(world, cell.north()) && isWall(world, cell.south()) || isWall(world, cell.east()) && isWall(world, cell.west()));
   }

   private static boolean isWall(ClientWorld world, BlockPos pos) {
      return world.getBlockState(pos).isFullCube(world, pos);
   }

   static BlockHitResult ray(ClientWorld world, ClientPlayerEntity player, Vec3d from, Vec3d to) {
      return world.raycast(new RaycastContext(from, to, RaycastContext.ShapeType.OUTLINE, RaycastContext.FluidHandling.NONE, player));
   }

   static boolean isFiller(ItemStack stack) {
      return FILLER.contains(stack.getItem());
   }

   static int countBlocks(ClientPlayerEntity player) {
      int count = 0;
      for (int i = 0; i < 36; i++) {
         ItemStack st = player.getInventory().getStack(i);
         count += FILLER.contains(st.getItem()) ? st.getCount() : 0;
      }

      return count;
   }

   /** Bierze do ręki zwykły kamień lub ziemię, w razie potrzeby z plecaka. */
   static boolean holdBlocks(MinecraftClient client, ClientPlayerEntity player) {
      for (int i = 0; i < 36; i++) {
         ItemStack st = player.getInventory().getStack(i);
         if (!FILLER.contains(st.getItem())) {
            continue;
         }

         if (i < 9) {
            AutoMinerEngine.setSelectedSlot(client, player, i);
         } else {
            // Slot 8 to zwykle śmieci, a nie kilof czy jedzenie.
            client.interactionManager.clickSlot(player.playerScreenHandler.syncId, i, 8, SlotActionType.SWAP, player);
            AutoMinerEngine.setSelectedSlot(client, player, 8);
         }

         return true;
      }

      return false;
   }

   private static double score(ClientWorld world, ClientPlayerEntity player, List<Threat> threats, BlockPos pos, int depth, boolean exploding) {
      double score = Math.min(nearest(threats, pos), exploding ? 12.0 : 5.0) - depth * 0.2;
      return exploding && hiddenFrom(world, player, threats.get(0).entity, pos) ? score + 4.0 : score;
   }

   private static boolean hiddenFrom(ClientWorld world, ClientPlayerEntity player, Entity e, BlockPos pos) {
      Vec3d eye = new Vec3d(pos.getX() + 0.5, pos.getY() + 1.62, pos.getZ() + 0.5);
      return world.raycast(new RaycastContext(e.getEyePos(), eye, RaycastContext.ShapeType.COLLIDER, RaycastContext.FluidHandling.NONE, player)).getType()
         != HitResult.Type.MISS;
   }

   private static double nearest(List<Threat> threats, BlockPos pos) {
      double min = Double.MAX_VALUE;
      for (Threat t : threats) {
         min = Math.min(min, distance(t.entity, pos));
      }

      return min;
   }

   private static double distance(Entity e, BlockPos pos) {
      return Math.sqrt(e.squaredDistanceTo(pos.getX() + 0.5, pos.getY(), pos.getZ() + 0.5));
   }
}
