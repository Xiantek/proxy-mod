package com.autominer;

import com.autominer.mixin.BossBarHudAccessor;
import com.autominer.mixin.PlayerInventoryAccessor;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.Deque;
import java.util.EnumMap;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Iterator;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.PriorityQueue;
import java.util.Set;
import java.util.UUID;
import java.util.Map.Entry;
import net.minecraft.block.BarrelBlock;
import net.minecraft.block.Block;
import net.minecraft.block.BlockState;
import net.minecraft.block.Blocks;
import net.minecraft.block.ChestBlock;
import net.minecraft.block.FallingBlock;
import net.minecraft.block.HopperBlock;
import net.minecraft.block.ShulkerBoxBlock;
import net.minecraft.block.TrapdoorBlock;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.hud.ClientBossBar;
import net.minecraft.client.gui.screen.DisconnectedScreen;
import net.minecraft.client.gui.screen.GameMenuScreen;
import net.minecraft.client.gui.screen.TitleScreen;
import net.minecraft.client.gui.screen.ingame.HandledScreen;
import net.minecraft.client.gui.screen.multiplayer.MultiplayerScreen;
import net.minecraft.client.network.AbstractClientPlayerEntity;
import net.minecraft.client.network.ClientPlayerEntity;
import net.minecraft.client.network.PlayerListEntry;
import net.minecraft.client.network.ClientPlayNetworkHandler;
import net.minecraft.client.sound.PositionedSoundInstance;
import net.minecraft.client.world.ClientWorld;
import net.minecraft.component.DataComponentTypes;
import net.minecraft.component.type.FoodComponent;
import net.minecraft.component.type.ItemEnchantmentsComponent;
import net.minecraft.enchantment.Enchantment;
import net.minecraft.entity.Entity;
import net.minecraft.entity.FallingBlockEntity;
import net.minecraft.entity.ItemEntity;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.item.BlockItem;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.item.Items;
import net.minecraft.registry.entry.RegistryEntry;
import net.minecraft.registry.tag.FluidTags;
import net.minecraft.registry.tag.ItemTags;
import net.minecraft.screen.ScreenHandler;
import net.minecraft.screen.slot.Slot;
import net.minecraft.screen.slot.SlotActionType;
import net.minecraft.sound.SoundEvents;
import net.minecraft.text.Text;
import net.minecraft.util.Hand;
import net.minecraft.util.hit.BlockHitResult;
import net.minecraft.util.hit.HitResult;
import net.minecraft.util.hit.HitResult.Type;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.Box;
import net.minecraft.util.math.Direction;
import net.minecraft.util.math.MathHelper;
import net.minecraft.util.math.Vec3d;
import net.minecraft.util.math.Direction.Axis;
import net.minecraft.util.shape.VoxelShape;
import net.minecraft.world.RaycastContext;
import net.minecraft.world.World;
import net.minecraft.world.RaycastContext.FluidHandling;
import net.minecraft.world.RaycastContext.ShapeType;

public final class AutoMinerEngine {
   private static final Set<Block> DANGEROUS_BLOCKS = Set.of(
      Blocks.LAVA,
      Blocks.WATER,
      Blocks.MAGMA_BLOCK,
      Blocks.FIRE,
      Blocks.SOUL_FIRE,
      Blocks.CAMPFIRE,
      Blocks.SOUL_CAMPFIRE,
      Blocks.CACTUS,
      Blocks.SWEET_BERRY_BUSH,
      Blocks.WITHER_ROSE,
      Blocks.POWDER_SNOW,
      Blocks.COBWEB,
      Blocks.POINTED_DRIPSTONE,
      Blocks.NETHER_PORTAL,
      Blocks.END_PORTAL,
      Blocks.SPAWNER,
      Blocks.TRIAL_SPAWNER
   );
   private static final Set<Item> BAD_FOODS = Set.of(
      Items.ROTTEN_FLESH, Items.SPIDER_EYE, Items.PUFFERFISH, Items.POISONOUS_POTATO, Items.CHORUS_FRUIT, Items.SUSPICIOUS_STEW
   );
   private static final Set<Item> SELLABLE_JUNK = Set.of(
      Items.COBBLESTONE,
      Items.COBBLED_DEEPSLATE,
      Items.STONE,
      Items.DEEPSLATE,
      Items.TUFF,
      Items.GRANITE,
      Items.DIORITE,
      Items.ANDESITE,
      Items.DIRT,
      Items.GRASS_BLOCK,
      Items.COARSE_DIRT,
      Items.PODZOL,
      Items.MYCELIUM,
      Items.GRAVEL,
      Items.SAND,
      Items.RED_SAND,
      Items.SANDSTONE,
      Items.RED_SANDSTONE,
      Items.NETHERRACK,
      Items.BASALT,
      Items.SMOOTH_BASALT,
      Items.BLACKSTONE,
      Items.CALCITE,
      Items.DRIPSTONE_BLOCK,
      Items.FLINT,
      Items.CLAY_BALL,
      Items.CLAY,
      Items.SOUL_SAND,
      Items.SOUL_SOIL,
      Items.MOSSY_COBBLESTONE,
      Items.MOSS_BLOCK,
      Items.MOSS_CARPET,
      Items.GLOW_LICHEN,
      Items.HANGING_ROOTS,
      Items.BIG_DRIPLEAF,
      Items.SMALL_DRIPLEAF,
      Items.VINE,
      Items.SCULK,
      Items.SCULK_VEIN,
      Items.POINTED_DRIPSTONE,
      Items.ROOTED_DIRT,
      Items.MUD,
      Items.WHEAT_SEEDS,
      Items.ROTTEN_FLESH,
      Items.BONE,
      Items.STRING,
      Items.SPIDER_EYE,
      Items.SNOWBALL,
      Items.BROWN_MUSHROOM,
      Items.RED_MUSHROOM,
      Items.GUNPOWDER,
      Items.ARROW,
      Items.LEATHER,
      Items.FEATHER,
      Items.INK_SAC,
      Items.GLOW_INK_SAC,
      Items.RAIL,
      Items.TORCH,
      Items.COBWEB
   );
   private static final Direction[] HORIZONTAL_DIRS = new Direction[]{Direction.NORTH, Direction.EAST, Direction.SOUTH, Direction.WEST};
   private static final double REACH_SQ = 18.0625;
   private static final double ORE_CLOSE_HORIZ_SQ = 3.8024999999999998;
   private static boolean running = false;
   private static AutoMinerEngine.State state = State.IDLE;
   private static String detail = "";
   private static Direction tunnelDir = Direction.NORTH;
   private static int startY = 0;
   private static int baseY = 0;
   private static int avoidSideBias = 1;
   private static final LinkedHashSet<BlockPos> veinQueue = new LinkedHashSet<>();
   private static final Map<BlockPos, Long> tempBlocked = new HashMap<>();
   private static final Map<Integer, Long> ignoredDropIds = new HashMap<>();
   private static final Map<BlockPos, Long> recentMinedOres = new HashMap<>();
   private static final Map<BlockPos, Long> pendingDropZones = new HashMap<>();
   private static final Map<BlockPos, Long> pendingDropZoneBornTick = new HashMap<>();
   private static final Map<BlockPos, Long> antiXrayWatch = new HashMap<>();
   private static final Map<BlockPos, Integer> breakAttemptCount = new HashMap<>();
   private static final Map<BlockPos, Long> breakAttemptExpiry = new HashMap<>();
   /** Blok, który serwer przywrócił, i do kiedy bot stoi przy nim cofnięty. */
   private static BlockPos returnedPos = null;
   /** Bloki, które bot naprawdę chce teraz wykopać. */
   private static final Set<BlockPos> mayBreak = new HashSet<>();
   private static final Map<BlockPos, Integer> returnedSeen = new HashMap<>();
   private static long returnedUntil = 0L;
   private static int airTicks = 0;
   private static BlockPos aheadFrom = null;
   private static long aheadUntil = 0L;
   private static final List<BlockPos> aheadSteps = new ArrayList<>();
   private static final Map<Direction, Long> recentFailedDirs = new HashMap<>();
   private static final ArrayDeque<BlockPos> path = new ArrayDeque<>();
   private static Direction borderBlockedDir = null;
   private static long borderBlockedUntilTick = 0L;
   private static BlockPos borderTriggerPos = null;
   private static boolean sectorEscaping = false;
   private static boolean escapingNationClaim = false;
   private static int sectorEscapeTicks = 0;
   private static int escapeRoom = 0;
   private static final int WALL_AHEAD = 8;
   private static final int WALL_BESIDE = 3;
   private static int sectorClearTicks = 0;
   private static int sectorEscapeTry = 0;
   private static long nextSectorTurnTick = 0L;
   private static long nextRotateDirTick = 0L;
   private static int protectedHitsRecent = 0;
   private static long lastProtectedHitTick = 0L;
   private static int noBreakMiningTicks = 0;
   private static BlockPos noBreakAnchorPos = null;
   private static int consecutiveLateralDetours = 0;
   private static int detourYHoldTicks = 0;
   private static int waterEscapeTicks = 0;
   private static long lastRotateNotifyTick = -200L;
   private static BlockPos fallingPileCol = null;
   private static long fallingPileHoldUntilTick = 0L;
   /** Do tego tiku wolno kopać pod wysokim słupem żwiru, bo innej drogi nie ma. */
   private static long pilesAllowedUntil = 0L;
   private static BlockPos miningPos = null;
   private static BlockPos activeOreTarget = null;
   private static boolean miningWasOre = false;
   private static OreType miningOreType = null;
   private static boolean miningWasFalling = false;
   private static boolean miningWasOutlineSoft = false;
   private static int miningTicks = 0;
   private static int miningHitTicks = 0;
   private static int miningMissTicks = 0;
   private static int recenterAttemptsOnPos = 0;
   private static int recenterTicks = 0;
   private static int cornerRecenterTicks = 0;
   private static BlockPos cornerRecenterBlock = null;
   private static int toolSwitchPauseTicks = 0;
   private static int walkStepTicks = 0;
   private static BlockPos lastWalkStep = null;
   private static double prevTickX = Double.NaN;
   private static double prevTickZ = Double.NaN;
   private static double anchorX = Double.NaN;
   private static double anchorY = Double.NaN;
   private static double anchorZ = Double.NaN;
   private static long anchorTick = 0L;
   private static int stuckRecoveryStage = 0;
   private static int stuckWalkTicks = 0;
   private static BlockPos stuckBreakTarget = null;
   private static int stuckBreakTicks = 0;
   private static int activeDropEntityId = -1;
   private static int dropPickupTicks = 0;
   private static int dropLeanTicks = 0;
   private static int dropPathFailTicks = 0;
   private static boolean dropWallLeanActive = false;
   private static boolean dropPathIsFallback = false;
   private static int antiXrayHoldTicks = 0;
   private static int dropSpawnWaitTicks = 0;
   private static long nextOreCheckTick = 0L;
   private static final Map<Integer, Integer> dropFailCount = new HashMap<>();
   private static int dropSpawnWaitBaseline = 0;
   private static BlockPos dropSpawnWaitPos = null;
   private static long dropNearTick = -100L;
   private static int prevTickNonJunkCount = -1;
   private static final float STEADY_TUNNEL_PITCH = 26.5F;
   private static boolean aimActive = false;
   private static float aimTargetYaw = 0.0F;
   private static float aimTargetPitch = 0.0F;
   private static float aimResponsiveness = 11.0F;
   private static float aimMaxDegPerSec = 280.0F;
   private static long lastFrameNanos = 0L;
   private static float aimYawSpeed = 0.0F;
   private static float aimPitchSpeed = 0.0F;
   private static BlockPos calmAimBlock = null;
   private static Vec3d calmAimPoint = null;
   private static float moveYaw = 0.0F;
   private static BlockPos lastMinedOre = null;
   private static BlockPos lastScan = null;
   private static int repairFails = 0;
   /** Na ile kratek do przodu wolno kopać. Przy dojściu do rudy tylko do końca prostego odcinka. */
   private static int tunnelReach = 3;
   /** Trwa runStraight. Jeśli prosto się nie da, zgłasza to przez straightBlocked, zamiast szukać objazdu, który znów wywołałby runStraight. */
   private static boolean straightRun = false;
   private static boolean straightBlocked = false;
   /** Wyniki sprawdzania bloków z tego ticku. Planowanie pyta o ten sam blok dziesiątki razy. */
   private static final it.unimi.dsi.fastutil.longs.Long2ByteOpenHashMap STAND = new it.unimi.dsi.fastutil.longs.Long2ByteOpenHashMap();
   private static final it.unimi.dsi.fastutil.longs.Long2ByteOpenHashMap BREAK = new it.unimi.dsi.fastutil.longs.Long2ByteOpenHashMap();
   private static final Map<BlockPos, Integer> oreFails = new HashMap<>();
   private static final Map<BlockPos, Integer> oreIdleTicks = new HashMap<>();
   private static final int ORE_IDLE_LIMIT = 45;
   private static BlockPos oreArrival = null;
   private static BlockPos oreArrivalFor = null;
   private static final Map<BlockPos, Long> oreMemory = new HashMap<>();
   /** Następny blok po tym, który bot właśnie kopie. Kamera zaczyna do niego jechać wcześniej. */
   /** Tak blisko w poziomie bot podchodzi, zanim stanie i zacznie kopać. */
   private static final double NEAR_SQ = 3.8;
   private static BlockPos noWayTo = null;
   private static long noWayUntil = 0L;
   private static BlockPos leadFor = null;
   private static BlockPos leadTo = null;
   private static long lastBreakTick = -100L;
   private static final org.slf4j.Logger LOG = org.slf4j.LoggerFactory.getLogger("AutoMiner");
   private static int failures = 0;
   private static long lastFailureTick = -10000L;
   private static BlockPos plugPos = null;
   private static long plugFrom = 0L;
   private static long plugUntil = 0L;
   private static boolean canPlug = false;
   private static int steadyTunnelMissTicks = 0;
   private static boolean steadyTunnelFallback = false;
   private static long lastFastTunnelTick = -100L;
   private static long lastInstamineTunnelTick = -100L;
   private static BlockPos lastStableAimBlock = null;
   private static Vec3d lastStableAimPoint = null;
   private static boolean eating = false;
   private static int foodSlot = -1;
   private static int restoreSlot = -1;
   private static Hand eatHand = Hand.MAIN_HAND;
   private static int eatTicks = 0;
   private static int repairSlot = -1;
   private static int repairPhaseTicks = 0;
   private static boolean repairCommandSent = false;
   private static long nextRepairTick = 0L;
   private static AutoMinerEngine.SellPhase sellPhase = SellPhase.NONE;
   private static int sellPhaseTicks = 0;
   private static int sellGuiWaitTicks = 0;
   private static int sellMovedCount = 0;
   private static int sellAttemptsInRow = 0;
   private static int koszAttemptsInRow = 0;
   private static boolean sellInKoszMode = false;
   private static final Set<Integer> sellTriedSlots = new HashSet<>();
   private static long nextSellTick = 0L;
   private static long nextCommandTick = 0L;
   private static AutoMinerEngine.StashPhase stashPhase = StashPhase.NONE;
   private static int stashPhaseTicks = 0;
   private static int stashGuiWaitTicks = 0;
   private static int stashRetryCount = 0;
   private static int stashMovedGoldCount = 0;
   private static int stashLandedTicks = 0;
   private static boolean stashInBase = false;
   private static boolean stashStandalone = false;
   private static boolean stashSaveHomeOnly = false;
   private static boolean stashAfterDeath = false;
   /** Nieudane kursy z rzędu. Po trzech pełny ekwipunek kończy kopanie. */
   private static int stashFails = 0;
   /** Co leżało w oknie sprzedaży, ile tego samego zostało przy graczu i czego serwer nie kupuje. */
   private static final Map<Item, Integer> soldOffer = new HashMap<>();
   private static final Map<Item, Integer> soldOfferKept = new HashMap<>();
   private static final Set<Item> refusedItems = new HashSet<>();
   private static long refusedCheckTick = 0L;
   private static boolean trashLeftovers = false;
   private static int freeSpaceTicks = 0;
   /** Kopalnia jest zapisana na serwerze, więc po śmierci jest dokąd wrócić. */
   private static boolean mineHomeSaved = false;
   private static boolean diedWhileMining = false;
   private static int deathTicks = 0;
   private static boolean stashSectorTransferred = false;
   private static long stashTransferGraceUntilMs = 0L;
   private static long nextStashTick = 0L;
   /** Od kiedy jest dość rud na kurs. -1: jeszcze za mało. */
   private static long stashDueTick = -1L;
   private static long stashRetryTick = 0L;
   private static BlockPos stashPreTpPos = null;
   private static BlockPos stashBaseSpawnPos = null;
   private static BlockPos stashDropShaftPos = null;
   private static BlockPos stashLastPlugPos = null;
   private static long stashNextPlugBreakTick = 0L;
   private static BlockPos stashChestPos = null;
   private static final ArrayDeque<BlockPos> stashWalkPath = new ArrayDeque<>();
   private static final Set<Integer> stashTriedSlots = new HashSet<>();
   private static long tickCounter = 0L;
   private static long lastWarningPingTick = -100L;
   private static int oresMinedSession = 0;
   private static final EnumMap<OreType, Integer> sessionOreBlocks = new EnumMap<>(OreType.class);
   private static final EnumMap<OreType, Integer> sessionOreItems = new EnumMap<>(OreType.class);
   private static final EnumMap<OreType, Integer> prevOreInvCounts = new EnumMap<>(OreType.class);
   private static boolean prevOreInvValid = false;
   private static long sessionMiningActiveMs = 0L;
   private static long lastStatsTickMs = 0L;
   private static int activeEffLevel = 0;
   private static String nearestPlayerName = null;
   private static double nearestPlayerDist = Double.MAX_VALUE;
   private static int nearestPlayerDy = 0;
   private static boolean nearestPlayerInvisible = false;
   private static String lastDisconnectReason = null;

   private AutoMinerEngine() {
   }

   /** Gdzie jest kurs do skrzynki. 0: w kopalni, 1: przy skrzynce. */
   static float tripPosition() {
      int phase = stashPhase.ordinal();
      if (phase >= StashPhase.BASE_FIND_DROP.ordinal() && phase <= StashPhase.BASE_DEPOSIT_GOLD.ordinal()) {
         return 1.0F;
      }

      boolean travelling = phase >= StashPhase.TP_BASE_SEND.ordinal() && phase <= StashPhase.TP_BASE_WAIT.ordinal()
         || phase >= StashPhase.RETURN_HOME_SEND.ordinal() && phase <= StashPhase.RETURN_HOME_WAIT_TP.ordinal();
      return travelling ? 0.5F : 0.0F;
   }

   public static boolean isRunning() {
      return running;
   }

   public static AutoMinerEngine.State getState() {
      return state;
   }

   public static String getDetail() {
      return detail;
   }

   public static int getOresMinedSession() {
      return oresMinedSession;
   }

   public static long getSessionDurationMs() {
      return sessionMiningActiveMs;
   }

   public static int getOreBlocksMined(OreType ore) {
      return ore == null ? 0 : sessionOreBlocks.getOrDefault(ore, 0);
   }

   public static int getOreItemsCollected(OreType ore) {
      return ore == null ? 0 : sessionOreItems.getOrDefault(ore, 0);
   }

   public static int getTotalOreItemsCollected() {
      return getTotalOreItemsCollected(AutoMinerClient.getConfig());
   }

   public static int getTotalOreItemsCollected(AutoMinerConfig cfg) {
      int total = 0;

      for (Entry<OreType, Integer> e : sessionOreItems.entrySet()) {
         if (cfg == null || cfg.isOreSelected(e.getKey())) {
            total += e.getValue();
         }
      }

      return total;
   }

   public static int getTotalOreBlocksMined(AutoMinerConfig cfg) {
      int total = 0;

      for (Entry<OreType, Integer> e : sessionOreBlocks.entrySet()) {
         if (cfg == null || cfg.isOreSelected(e.getKey())) {
            total += e.getValue();
         }
      }

      return total;
   }

   public static double getRatePerHour(int count, long durationMs) {
      return count > 0 && durationMs >= 3000L ? count * 3600000.0 / durationMs : 0.0;
   }

   public static String formatPerHour(int count, long durationMs) {
      if (durationMs < 3000L) {
         return "—/h";
      } else {
         long perH = Math.round(getRatePerHour(count, durationMs));
         return perH >= 10000L ? String.format(Locale.ROOT, "%.1fk/h", perH / 1000.0) : perH + "/h";
      }
   }

   public static String formatDuration(long ms) {
      long totalSec = Math.max(0L, ms / 1000L);
      long hours = totalSec / 3600L;
      long mins = totalSec % 3600L / 60L;
      long secs = totalSec % 60L;
      if (totalSec < 60L) {
         return secs + "s";
      }

      return hours > 0L ? String.format(Locale.ROOT, "%dh %02dm", hours, mins) : String.format(Locale.ROOT, "%dm %02ds", mins, secs);
   }

   public static String formatStacksCompact(int items) {
      return items >= 64 ? String.format(Locale.ROOT, "%.1f st.", items / 64.0) : items + " szt.";
   }

   public static OreType getTopStatOre(AutoMinerConfig cfg) {
      OreType best = null;
      int bestScore = -1;

      for (OreType ore : OreType.values()) {
         if (cfg == null || cfg.isOreSelected(ore)) {
            int items = sessionOreItems.getOrDefault(ore, 0);
            int blocks = sessionOreBlocks.getOrDefault(ore, 0);
            int score = items * 10 + blocks;
            if (score > bestScore) {
               bestScore = score;
               best = ore;
            }
         }
      }

      return best;
   }

   public static void resetSessionStats(MinecraftClient client) {
      oresMinedSession = 0;
      sessionOreBlocks.clear();
      sessionOreItems.clear();
      prevOreInvCounts.clear();
      prevOreInvValid = false;
      sessionMiningActiveMs = 0L;
      lastStatsTickMs = running ? System.currentTimeMillis() : 0L;
      if (client != null && client.player != null) {
         snapshotOreInventory(client.player);
      }
   }

   public static List<String> buildChatStatsSummary(AutoMinerConfig cfg) {
      List<String> lines = new ArrayList<>();
      long ms = sessionMiningActiveMs;
      int totalItems = getTotalOreItemsCollected(cfg);
      int totalBlocks = getTotalOreBlocksMined(cfg);
      lines.add(
         "§b[AutoMiner] §fStatystyki zaznaczonych rud §7("
            + formatDuration(ms)
            + ")§f: §a"
            + totalItems
            + " szt. §7("
            + totalBlocks
            + " bl.) · §b"
            + formatPerHour(totalItems, ms)
      );
      List<OreType> shown = new ArrayList<>();

      for (OreType ore : OreType.values()) {
         if (cfg == null || cfg.isOreSelected(ore)) {
            shown.add(ore);
         }
      }

      shown.sort((a, b) -> Integer.compare(getOreItemsCollected(b) * 10 + getOreBlocksMined(b), getOreItemsCollected(a) * 10 + getOreBlocksMined(a)));

      for (OreType orex : shown) {
         int items = getOreItemsCollected(orex);
         int blocks = getOreBlocksMined(orex);
         String extra = items >= 64 ? " (" + formatStacksCompact(items) + ")" : "";
         lines.add("  §7• §f" + orex.displayName() + ": §e" + items + " szt." + extra + " §7(" + blocks + " bl.) — §b" + formatPerHour(items, ms));
      }

      return lines;
   }

   private static void snapshotOreInventory(ClientPlayerEntity player) {
      AutoMinerConfig cfg = AutoMinerClient.getConfig();
      prevOreInvCounts.clear();

      for (int i = 0; i < 36; i++) {
         ItemStack stack = player.getInventory().getStack(i);
         if (!stack.isEmpty()) {
            OreType ore = oreTypeForDropItem(stack.getItem());
            if (ore != null && (cfg == null || cfg.isOreSelected(ore))) {
               prevOreInvCounts.merge(ore, stack.getCount(), Integer::sum);
            }
         }
      }

      prevOreInvValid = true;
   }

   private static void updateSessionStatsTick(ClientPlayerEntity player, AutoMinerConfig cfg, boolean active) {
      long now = System.currentTimeMillis();
      if (active) {
         if (lastStatsTickMs > 0L && now > lastStatsTickMs) {
            sessionMiningActiveMs = sessionMiningActiveMs + Math.min(1000L, now - lastStatsTickMs);
         }

         lastStatsTickMs = now;
      } else {
         lastStatsTickMs = 0L;
      }

      if (player != null && active && stashPhase == StashPhase.NONE && sellPhase == SellPhase.NONE) {
         EnumMap<OreType, Integer> cur = new EnumMap<>(OreType.class);

         for (int i = 0; i < 36; i++) {
            ItemStack stack = player.getInventory().getStack(i);
            if (!stack.isEmpty()) {
               OreType ore = oreTypeForDropItem(stack.getItem());
               if (ore != null && (cfg == null || cfg.isOreSelected(ore))) {
                  cur.merge(ore, stack.getCount(), Integer::sum);
               }
            }
         }

         if (prevOreInvValid) {
            for (Entry<OreType, Integer> e : cur.entrySet()) {
               int prev = prevOreInvCounts.getOrDefault(e.getKey(), 0);
               int diff = e.getValue() - prev;
               if (diff > 0) {
                  sessionOreItems.merge(e.getKey(), diff, Integer::sum);
               }
            }
         }

         prevOreInvCounts.clear();
         prevOreInvCounts.putAll(cur);
         prevOreInvValid = true;
      } else {
         prevOreInvValid = false;
      }
   }

   public static int getActiveEffLevel() {
      return activeEffLevel;
   }

   public static String getNearestPlayerName() {
      return nearestPlayerName;
   }

   public static double getNearestPlayerDist() {
      return nearestPlayerDist;
   }

   public static int getNearestPlayerDy() {
      return nearestPlayerDy;
   }

   public static boolean isNearestPlayerInvisible() {
      return nearestPlayerInvisible;
   }

   public static String getLastDisconnectReason() {
      return lastDisconnectReason;
   }

   public static void toggle(MinecraftClient client) {
      if (running) {
         stop(client, null);
      } else {
         start(client);
      }
   }

   public static void start(MinecraftClient client) {
      if (client.player != null && client.world != null) {
         running = true;
         tunnelDir = client.player.getHorizontalFacing();
         startY = client.player.getBlockPos().getY();
         baseY = resolveTargetY(client.world, startY, AutoMinerClient.getConfig());
         avoidSideBias = 1;
         veinQueue.clear();
         tempBlocked.clear();
         ignoredDropIds.clear();
      dropFailCount.clear();
         recentMinedOres.clear();
         pendingDropZones.clear();
         pendingDropZoneBornTick.clear();
         antiXrayWatch.clear();
         breakAttemptCount.clear();
         returnedSeen.clear();
         returnedPos = null;
         returnedUntil = 0L;
         breakAttemptExpiry.clear();
         recentFailedDirs.clear();
         Barrier.reset();
         borderBlockedDir = null;
         borderBlockedUntilTick = 0L;
         borderTriggerPos = null;
         sectorEscaping = false;
         escapingNationClaim = false;
         sectorEscapeTicks = 0;
         sectorClearTicks = 0;
         sectorEscapeTry = 0;
         nextSectorTurnTick = 0L;
         nextRotateDirTick = 0L;
         protectedHitsRecent = 0;
         lastProtectedHitTick = 0L;
         noBreakMiningTicks = 0;
         noBreakAnchorPos = null;
         consecutiveLateralDetours = 0;
         detourYHoldTicks = 0;
         waterEscapeTicks = 0;
         fallingPileCol = null;
         fallingPileHoldUntilTick = 0L;
         path.clear();
         miningPos = null;
         activeOreTarget = null;
         miningWasOre = false;
         miningOreType = null;
         miningWasFalling = false;
         miningWasOutlineSoft = false;
         miningTicks = 0;
         miningHitTicks = 0;
         miningMissTicks = 0;
         recenterAttemptsOnPos = 0;
         recenterTicks = 0;
         cornerRecenterTicks = 0;
         cornerRecenterBlock = null;
         toolSwitchPauseTicks = 0;
         walkStepTicks = 0;
         lastWalkStep = null;
         prevTickX = Double.NaN;
         prevTickZ = Double.NaN;
         anchorX = Double.NaN;
         anchorY = Double.NaN;
         anchorZ = Double.NaN;
         anchorTick = tickCounter;
         stuckRecoveryStage = 0;
         stuckWalkTicks = 0;
         stuckBreakTarget = null;
         stuckBreakTicks = 0;
         activeDropEntityId = -1;
         dropPickupTicks = 0;
         dropLeanTicks = 0;
         dropPathFailTicks = 0;
         dropWallLeanActive = false;
         dropPathIsFallback = false;
         antiXrayHoldTicks = 0;
         dropSpawnWaitTicks = 0;
         dropSpawnWaitBaseline = 0;
         dropSpawnWaitPos = null;
         prevTickNonJunkCount = -1;
         prevOreInvValid = false;
         aimActive = false;
         lastFrameNanos = 0L;
         steadyTunnelMissTicks = 0;
         steadyTunnelFallback = false;
         lastFastTunnelTick = -100L;
         lastInstamineTunnelTick = -100L;
         eating = false;
         repairSlot = -1;
         repairPhaseTicks = 0;
         repairCommandSent = false;
         nextRepairTick = 0L;
         sellPhase = SellPhase.NONE;
         sellPhaseTicks = 0;
         sellGuiWaitTicks = 0;
         sellMovedCount = 0;
         sellAttemptsInRow = 0;
         koszAttemptsInRow = 0;
         sellInKoszMode = false;
         sellTriedSlots.clear();
         nextSellTick = 0L;
         oresMinedSession = 0;
         activeEffLevel = getEnchantLevel(client.player.getMainHandStack(), "minecraft:efficiency");
         state = State.TUNNELING;
         detail = directionLabel(tunnelDir) + " Y=" + baseY;
         String yNote = baseY == startY ? "Y " + baseY : "schodki z Y " + startY + " na " + baseY;
         notifyPlayer(client, "§b[AutoMiner] §aStart §7(" + directionLabel(tunnelDir) + ", " + yNote + ")");
         diedWhileMining = false;
         noWayTo = null;
         MobGuard.reset();
         Bridge.reset();
         oreFails.clear();
         oreIdleTicks.clear();
         oreMemory.clear();
      }
   }

   public static void refreshTargetY(MinecraftClient client) {
      if (running && client != null && client.world != null && client.player != null) {
         int newBaseY = resolveTargetY(client.world, startY, AutoMinerClient.getConfig());
         if (newBaseY != baseY) {
            baseY = newBaseY;
            path.clear();
         }
      }
   }

   public static int resolveTargetY(World world, int fallbackStartY, AutoMinerConfig config) {
      boolean isNether = world != null && world.getRegistryKey() == World.NETHER;

      int target = switch (config.yMode) {
         case AUTO_ORE -> {
            Integer suggested = config.getSuggestedYForSelectedOres(isNether);
            yield suggested != null ? suggested : fallbackStartY;
         }
         case CUSTOM -> config.customTargetY;
         case START_Y -> fallbackStartY;
      };
      if (world != null) {
         int minAllowed = world.getBottomY() + 5;
         int maxAllowed = isNether ? 120 : world.getTopYInclusive() - 5;
         target = MathHelper.clamp(target, minAllowed, maxAllowed);
      }

      return target;
   }

   public static int getBaseY() {
      return baseY;
   }

   public static void stop(MinecraftClient client, String chatReason) {
      boolean wasRunning = running;
      running = false;
      lastStatsTickMs = 0L;
      prevOreInvValid = false;
      state = State.IDLE;
      detail = "";
      veinQueue.clear();
      ignoredDropIds.clear();
      dropFailCount.clear();
      recentMinedOres.clear();
      pendingDropZones.clear();
      pendingDropZoneBornTick.clear();
      antiXrayWatch.clear();
      breakAttemptCount.clear();
      returnedSeen.clear();
      returnedPos = null;
      returnedUntil = 0L;
      breakAttemptExpiry.clear();
      recentFailedDirs.clear();
      Barrier.reset();
      borderBlockedDir = null;
      borderBlockedUntilTick = 0L;
      borderTriggerPos = null;
      sectorEscaping = false;
      escapingNationClaim = false;
      sectorEscapeTicks = 0;
      sectorClearTicks = 0;
      sectorEscapeTry = 0;
      nextSectorTurnTick = 0L;
      nextRotateDirTick = 0L;
      protectedHitsRecent = 0;
      lastProtectedHitTick = 0L;
      noBreakMiningTicks = 0;
      noBreakAnchorPos = null;
      consecutiveLateralDetours = 0;
      detourYHoldTicks = 0;
      waterEscapeTicks = 0;
      fallingPileCol = null;
      fallingPileHoldUntilTick = 0L;
      path.clear();
      miningPos = null;
      activeOreTarget = null;
      miningWasOre = false;
      miningOreType = null;
      miningWasFalling = false;
      miningWasOutlineSoft = false;
      miningTicks = 0;
      miningHitTicks = 0;
      miningMissTicks = 0;
      recenterAttemptsOnPos = 0;
      recenterTicks = 0;
      cornerRecenterTicks = 0;
      cornerRecenterBlock = null;
      toolSwitchPauseTicks = 0;
      walkStepTicks = 0;
      lastWalkStep = null;
      prevTickX = Double.NaN;
      prevTickZ = Double.NaN;
      anchorX = Double.NaN;
      anchorY = Double.NaN;
      anchorZ = Double.NaN;
      anchorTick = tickCounter;
      stuckRecoveryStage = 0;
      stuckWalkTicks = 0;
      stuckBreakTarget = null;
      stuckBreakTicks = 0;
      activeDropEntityId = -1;
      dropPickupTicks = 0;
      dropLeanTicks = 0;
      dropPathFailTicks = 0;
      dropWallLeanActive = false;
      dropPathIsFallback = false;
      antiXrayHoldTicks = 0;
      dropSpawnWaitTicks = 0;
      dropSpawnWaitBaseline = 0;
      dropSpawnWaitPos = null;
      prevTickNonJunkCount = -1;
      prevOreInvValid = false;
      aimActive = false;
      lastFrameNanos = 0L;
      steadyTunnelMissTicks = 0;
      steadyTunnelFallback = false;
      lastFastTunnelTick = -100L;
      lastInstamineTunnelTick = -100L;
      lastStableAimBlock = null;
      lastStableAimPoint = null;
      if (eating) {
         finishEating(client);
      }

      repairSlot = -1;
      repairPhaseTicks = 0;
      repairCommandSent = false;
      sellPhase = SellPhase.NONE;
      sellPhaseTicks = 0;
      sellMovedCount = 0;
      sellAttemptsInRow = 0;
      koszAttemptsInRow = 0;
      sellInKoszMode = false;
      sellTriedSlots.clear();
      resetStashState();
      releaseControls(client);
      if (wasRunning && chatReason != null && client.player != null) {
         notifyPlayer(client, chatReason);
      } else if (wasRunning && client.player != null) {
         notifyPlayer(client, "§b[AutoMiner] §cWYŁĄCZONY");
      }
   }

   private static boolean isExpectingSectorTransfer() {
      return stashPhase == StashPhase.TP_BASE_WAIT
         || stashPhase == StashPhase.RETURN_HOME_WAIT_TP
         || stashPhase == StashPhase.TP_BASE_SEND
         || stashPhase == StashPhase.TP_BASE_GUI
         || stashPhase == StashPhase.RETURN_HOME_GUI;
   }

   private static boolean isRealDisconnectScreen(MinecraftClient client) {
      return client != null
         && (
            client.currentScreen instanceof TitleScreen
               || client.currentScreen instanceof MultiplayerScreen
               || client.currentScreen instanceof DisconnectedScreen
         );
   }

   public static void onWorldDisconnect(MinecraftClient client) {
      if (isExpectingSectorTransfer() && !isRealDisconnectScreen(client)) {
         stashSectorTransferred = true;
         stashTransferGraceUntilMs = System.currentTimeMillis() + 20000L;
         aimActive = false;
         path.clear();
         veinQueue.clear();
         tempBlocked.clear();
         stashWalkPath.clear();
         stashTriedSlots.clear();
         miningPos = null;
         activeOreTarget = null;
         miningWasOre = false;
         miningWasFalling = false;
         miningWasOutlineSoft = false;
         miningTicks = 0;
         miningHitTicks = 0;
         releaseControls(client);
      } else {
         forceFullWorldDisconnect(client);
      }
   }

   private static void forceFullWorldDisconnect(MinecraftClient client) {
      mineHomeSaved = false;
      running = false;
      lastStatsTickMs = 0L;
      prevOreInvValid = false;
      state = State.IDLE;
      detail = "";
      eating = false;
      repairSlot = -1;
      repairPhaseTicks = 0;
      repairCommandSent = false;
      sellPhase = SellPhase.NONE;
      sellPhaseTicks = 0;
      sellMovedCount = 0;
      sellAttemptsInRow = 0;
      koszAttemptsInRow = 0;
      sellInKoszMode = false;
      sellTriedSlots.clear();
      resetStashState();
      veinQueue.clear();
      ignoredDropIds.clear();
      dropFailCount.clear();
      recentMinedOres.clear();
      pendingDropZones.clear();
      pendingDropZoneBornTick.clear();
      antiXrayWatch.clear();
      breakAttemptCount.clear();
      returnedSeen.clear();
      returnedPos = null;
      returnedUntil = 0L;
      breakAttemptExpiry.clear();
      recentFailedDirs.clear();
      Barrier.reset();
      borderBlockedDir = null;
      borderBlockedUntilTick = 0L;
      borderTriggerPos = null;
      sectorEscaping = false;
      escapingNationClaim = false;
      sectorEscapeTicks = 0;
      sectorClearTicks = 0;
      sectorEscapeTry = 0;
      nextSectorTurnTick = 0L;
      nextRotateDirTick = 0L;
      protectedHitsRecent = 0;
      lastProtectedHitTick = 0L;
      noBreakMiningTicks = 0;
      noBreakAnchorPos = null;
      consecutiveLateralDetours = 0;
      detourYHoldTicks = 0;
      waterEscapeTicks = 0;
      fallingPileCol = null;
      fallingPileHoldUntilTick = 0L;
      path.clear();
      tempBlocked.clear();
      miningPos = null;
      activeOreTarget = null;
      miningWasOre = false;
      miningOreType = null;
      miningWasFalling = false;
      miningWasOutlineSoft = false;
      miningTicks = 0;
      miningHitTicks = 0;
      miningMissTicks = 0;
      recenterAttemptsOnPos = 0;
      recenterTicks = 0;
      cornerRecenterTicks = 0;
      cornerRecenterBlock = null;
      stuckWalkTicks = 0;
      stuckBreakTarget = null;
      stuckBreakTicks = 0;
      prevTickX = Double.NaN;
      prevTickZ = Double.NaN;
      anchorX = Double.NaN;
      anchorY = Double.NaN;
      anchorZ = Double.NaN;
      stuckRecoveryStage = 0;
      activeDropEntityId = -1;
      dropPickupTicks = 0;
      dropLeanTicks = 0;
      dropPathFailTicks = 0;
      dropWallLeanActive = false;
      dropPathIsFallback = false;
      antiXrayHoldTicks = 0;
      dropSpawnWaitTicks = 0;
      dropSpawnWaitBaseline = 0;
      dropSpawnWaitPos = null;
      prevTickNonJunkCount = -1;
      prevOreInvValid = false;
      aimActive = false;
      lastFrameNanos = 0L;
      steadyTunnelMissTicks = 0;
      steadyTunnelFallback = false;
      lastFastTunnelTick = -100L;
      lastInstamineTunnelTick = -100L;
      nearestPlayerName = null;
      nearestPlayerDist = Double.MAX_VALUE;
      nearestPlayerDy = 0;
      nearestPlayerInvisible = false;
      releaseControls(client);
   }

   public static void onRenderFrame(MinecraftClient client) {
      if ((running || stashPhase != StashPhase.NONE)
         && aimActive
         && client.player != null
         && !isPausedByScreen(client, AutoMinerClient.getConfig())) {
         long now = System.nanoTime();
         float dt = lastFrameNanos == 0L ? 0.008F : MathHelper.clamp((float)(now - lastFrameNanos) / 1.0E9F, 5.0E-4F, 0.25F);
         lastFrameNanos = now;
         ClientPlayerEntity player = client.player;
         // Przy małej liczbie klatek obrót liczy się w kilku krokach, żeby był tak samo szybki i gładki.
         int steps = Math.max(1, (int)Math.ceil(dt / 0.02F));
         float part = dt / steps;
         float omega = aimResponsiveness * 1.1F;
         float yaw = player.getYaw();
         float pitch = player.getPitch();
         for (int i = 0; i < steps; i++) {
            aimYawSpeed = springSpeed(aimYawSpeed, MathHelper.wrapDegrees(aimTargetYaw - yaw), omega, part);
            aimPitchSpeed = springSpeed(aimPitchSpeed, MathHelper.clamp(aimTargetPitch, -90.0F, 90.0F) - pitch, omega, part);
            yaw += aimYawSpeed * part;
            pitch = MathHelper.clamp(pitch + aimPitchSpeed * part, -90.0F, 90.0F);
         }

         player.setYaw(yaw);
         player.setPitch(pitch);
      } else {
         lastFrameNanos = 0L;
         aimYawSpeed = 0.0F;
         aimPitchSpeed = 0.0F;
      }
   }

   /** Sprężyna bez przeregulowania: kamera łagodnie rusza i łagodnie staje na celu. */
   private static float springSpeed(float speed, float diff, float omega, float dt) {
      float decay = (float)Math.exp(-omega * dt);
      float next = (speed + (omega * diff - speed) * omega * dt) * decay;
      return MathHelper.clamp(next, -aimMaxDegPerSec, aimMaxDegPerSec);
   }

   public static void tickSafetyOnly(MinecraftClient client) {
      ClientPlayerEntity player = client.player;
      ClientWorld world = client.world;
      if (player != null && world != null) {
         checkSafetyAndDisconnect(client, player, world, AutoMinerClient.getConfig());
      }
   }

   /** Błąd moda nie może wyłączyć gry: czyści plan i kopie dalej, a gdy błędy się powtarzają, kończy kopanie. */
   static void safeTick(MinecraftClient client) {
      try {
         tick(client);
      } catch (RuntimeException | StackOverflowError e) {
         LOG.error("Błąd podczas kopania", e);
         veinQueue.clear();
         path.clear();
         activeOreTarget = null;
         leadTo = null;
         plugPos = null;
         Bridge.reset();
         releaseControls(client);
         failures = tickCounter - lastFailureTick > 1200L ? 1 : failures + 1;
         lastFailureTick = tickCounter;
         if (failures >= 5 && running) {
            failures = 0;
            stop(client, "§b[AutoMiner] §cCoś poszło nie tak, kopanie zatrzymane. §7Szczegóły są w logs/latest.log.");
         }
      }
   }

   private static boolean guardAgainstMobs(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config) {
      boolean busy = MobGuard.handle(client, player, world, config, tickCounter);
      // Obrona ustala, za którymi ścianami stoi creeper, więc wcześniejsze sprawdzenia są nieaktualne.
      forgetChecks();
      return busy;
   }

   private static void forgetChecks() {
      STAND.clear();
      BREAK.clear();
   }

   public static void tick(MinecraftClient client) {
      tickCounter++;
      airTicks = client.player == null || client.player.isOnGround() ? 0 : airTicks + 1;
      forgetChecks();
      ClientPlayerEntity player = client.player;
      ClientWorld world = client.world;
      if (player != null && world != null && client.interactionManager != null) {
         AutoMinerConfig config = AutoMinerClient.getConfig();
         if (!handleDeath(client, player, config) && !checkSafetyAndDisconnect(client, player, world, config)) {
            if (!running && stashPhase == StashPhase.NONE) {
               lastStatsTickMs = 0L;
               prevOreInvValid = false;
            } else {
               updateSessionStatsTick(player, config, running);
               int curNonJunkCount = countNonJunkInventoryItems(player, config);
               if (prevTickNonJunkCount < 0) {
                  prevTickNonJunkCount = curNonJunkCount;
               }

               Pickaxe.update(player, tickCounter);
               if (toolSwitchPauseTicks > 0) {
                  toolSwitchPauseTicks--;
               }

               try {
                  // W bazie i na spawnie bot tylko idzie do celu. W kopalni najpierw broni się przed mobami.
                  if (running && !stashInBase && guardAgainstMobs(client, player, world, config)) {
                     anchorX = Double.NaN;
                     anchorTick = tickCounter;
                     return;
                  }

                  if (stashPhase != StashPhase.NONE) {
                     anchorX = Double.NaN;
                     anchorTick = tickCounter;
                     if (handleActiveStash(client, player, world, config)) {
                        return;
                     }

                     if (!running) {
                        return;
                     }
                  }

                  if (sellPhase != SellPhase.NONE) {
                     aimActive = false;
                     anchorX = Double.NaN;
                     anchorTick = tickCounter;
                     if (handleActiveSell(client, player, config)) {
                        return;
                     }
                  }

                  if (isPausedByScreen(client, config)) {
                     aimActive = false;
                     anchorX = Double.NaN;
                     anchorTick = tickCounter;
                     releaseControls(client);
                  } else {
                     cleanupTimers();
                     if (miningPos != null && isBlockFinishedBreaking(world, miningPos, world.getBlockState(miningPos), miningWasOutlineSoft)) {
                        onBlockBroken(world, player, miningPos, config, miningWasOre, miningOreType, miningWasFalling, miningWasOutlineSoft, curNonJunkCount);
                        miningPos = null;
                        miningWasOre = false;
                        miningOreType = null;
                        miningWasFalling = false;
                        miningWasOutlineSoft = false;
                        miningTicks = 0;
                        miningHitTicks = 0;
                     }

                     if (detourYHoldTicks > 0 && path.isEmpty()) {
                        detourYHoldTicks--;
                     }

                     if (waterEscapeTicks > 0) {
                        waterEscapeTicks--;
                     }

                     if (stepOutOfPile(client, player, world, config)) {
                        anchorX = Double.NaN;
                        anchorTick = tickCounter;
                        return;
                     }

                     if (checkInventoryFullOrSell(client, player, config)) {
                        aimActive = false;
                        anchorX = Double.NaN;
                        anchorTick = tickCounter;
                     } else if (handleAutoEat(client, player, config)) {
                        aimActive = false;
                        anchorX = Double.NaN;
                        anchorTick = tickCounter;
                     } else if (handleAutoRepair(client, player, config)) {
                        aimActive = false;
                        anchorX = Double.NaN;
                        anchorTick = tickCounter;
                     } else {
                        if ((tickCounter & 15L) == 0L) {
                           canPlug = MobGuard.countBlocks(player) >= 6;
                           forgetChecks();
                        }

                        if (plugLeak(client, player, world)) {
                           return;
                        }

                        if (Bridge.tick(client, player, world, tickCounter)) {
                           return;
                        }

                        handleSectorBorderAndRetreat(client, player, world);
                        if (!sectorEscaping) {
                           scanNearbyOres(world, player, config, curNonJunkCount);
                        }

                        checkGlobalStuckBubble(client, player, world, config);
                        dropWallLeanActive = false;
                        if (waitForServer(client, player, world)) {
                           return;
                        }

                        if (recenterTicks > 0) {
                           recenterTicks--;
                           BlockPos feet = player.getBlockPos();
                           double dx = feet.getX() + 0.5 - player.getX();
                           double dz = feet.getZ() + 0.5 - player.getZ();
                           if (!(dx * dx + dz * dz < 0.09) && isSafeFloor(world, feet.down(), config)) {
                              cancelMining(client);
                              aimActive = false;
                              steerTo(client, player, feet.getX() + 0.5, feet.getZ() + 0.5, true);
                              updateWalkStuckDetector(client, player, world, config);
                              return;
                           }

                           recenterTicks = 0;
                           releaseMovementKeys(client);
                        }

                        if (handleStuckObstruction(client, player, world, config)) {
                           prevTickX = player.getX();
                           prevTickZ = player.getZ();
                        } else {
                           if (!sectorEscaping && (dropSpawnWaitTicks > 0 || antiXrayHoldTicks > 0)) {
                              if (dropSpawnWaitTicks > 0) {
                                 if (curNonJunkCount > dropSpawnWaitBaseline && tickCounter - dropNearTick <= 2L) {
                                    // To wpadł przedmiot z poprzedniej rudy, a na ten z ostatniej trzeba jeszcze chwilę poczekać.
                                    dropSpawnWaitBaseline = curNonJunkCount;
                                 }

                                 noteDropNear(player, world, config);
                                 boolean gotInInv = curNonJunkCount > dropSpawnWaitBaseline;
                                 boolean dropVisible = config.collectOreDrops && hasFreshDrop(world, config, dropSpawnWaitPos);
                                 if (!gotInInv && !dropVisible && config.collectOreDrops) {
                                    if (!hasOreInReach(world, player) && !isOreNear(dropSpawnWaitPos, 5.5)) {
                                       dropSpawnWaitTicks--;
                                       if (antiXrayHoldTicks > 0) {
                                          antiXrayHoldTicks--;
                                       }

                                       aimActive = false;
                                       releaseMoveAndAttack(client);
                                       BlockPos cell = player.getBlockPos();
                                       BlockPos under = new BlockPos(dropSpawnWaitPos.getX(), cell.getY(), dropSpawnWaitPos.getZ());
                                       if (canStepBetween(world, cell, under, config) && countBlocksToBreakForStep(world, cell, under) == 0 && !isPileFalling(world, under)) {
                                          steerTo(client, player, under.getX() + 0.5, under.getZ() + 0.5, true);
                                       }

                                       state = State.COLLECTING;
                                       detail = "zbieram, co wypadło";
                                       return;
                                    }

                                    dropSpawnWaitTicks = 0;
                                    dropSpawnWaitPos = null;
                                 } else {
                                    dropSpawnWaitTicks = 0;
                                    dropSpawnWaitPos = null;
                                    if (dropVisible) {
                                       antiXrayHoldTicks = 0;
                                    }
                                 }
                              }

                              if (antiXrayHoldTicks > 0) {
                                 if (veinQueue.isEmpty() && (!config.collectOreDrops || !hasNearbyValuableDrop(player, world, config, null))) {
                                    antiXrayHoldTicks--;
                                    aimActive = false;
                                    releaseMoveAndAttack(client);
                                    state = State.MINING_ORE;
                                    detail = "sprawdzam żyłę...";
                                    return;
                                 }

                                 antiXrayHoldTicks = 0;
                              }
                           }

                           if (!sectorEscaping
                              && !veinQueue.isEmpty()
                              && shouldCollectBeforeOre(player, world, config)
                              && handleCollectDrops(client, player, world, config, 10.0)) {
                              updateWalkStuckDetector(client, player, world, config);
                           } else if (sectorEscaping || veinQueue.isEmpty() || !tickOreMining(client, player, world, config)) {
                              if (sectorEscaping || !handleCollectDrops(client, player, world, config, 10.0)) {
                                 tickTunnelMining(client, player, world, config);
                                 updateWalkStuckDetector(client, player, world, config);
                              } else {
                                 updateWalkStuckDetector(client, player, world, config);
                              }
                           }
                        }
                     }
                  }
               } finally {
                  holdAttackAfterBreak(client, player, world, config);
                  prevTickNonJunkCount = countNonJunkInventoryItems(player, config);
               }
            }
         }
      } else if (isExpectingSectorTransfer()) {
         if (isRealDisconnectScreen(client) || stashTransferGraceUntilMs > 0L && System.currentTimeMillis() > stashTransferGraceUntilMs) {
            forceFullWorldDisconnect(client);
         }
      } else {
         if (running || stashPhase != StashPhase.NONE) {
            forceFullWorldDisconnect(client);
         }
      }
   }

   private static boolean handleStuckObstruction(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config) {
      if (stuckBreakTarget == null) {
         return false;
      } else {
         BlockState st = world.getBlockState(stuckBreakTarget);
         boolean outlineSoft = isOutlineOnlySoftBlock(world, stuckBreakTarget, st);
         if ((outlineSoft || !isPassable(world, stuckBreakTarget, st))
            && !st.isAir()
            && isSafeToBreak(world, stuckBreakTarget, config)
            && stuckBreakTicks <= 60
            && !(player.getEyePos().squaredDistanceTo(Vec3d.ofCenter(stuckBreakTarget)) > 18.0625)) {
            stuckBreakTicks++;
            releaseMovementKeys(client);
            VisibleAim vis = findVisibleAimPoint(world, player, player.getEyePos(), stuckBreakTarget);
            Vec3d aimPt = vis != null ? vis.aimPoint : Vec3d.ofCenter(stuckBreakTarget);
            boolean isOre = config.isTargetOreBlock(st.getBlock());
            mineBlock(client, player, world, stuckBreakTarget, aimPt, config, isOre, null, 0);
            return true;
         } else {
            stuckBreakTarget = null;
            stuckBreakTicks = 0;
            stuckWalkTicks = 0;
            return false;
         }
      }
   }

   private static void updateWalkStuckDetector(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config) {
      double x = player.getX();
      double z = player.getZ();
      if (Double.isNaN(prevTickX)) {
         prevTickX = x;
         prevTickZ = z;
      } else {
         double movedSq = (x - prevTickX) * (x - prevTickX) + (z - prevTickZ) * (z - prevTickZ);
         if (dropWallLeanActive || client.options.attackKey.isPressed()) {
            stuckWalkTicks = 0;
            prevTickX = x;
            prevTickZ = z;
         } else if (movedSq >= 0.0025 && !player.horizontalCollision) {
            stuckWalkTicks = 0;
            prevTickX = x;
            prevTickZ = z;
         } else if (!player.isOnGround() && player.getVelocity().y > 0.08) {
            prevTickX = x;
            prevTickZ = z;
         } else {
            if (isMoving(client) && !client.options.attackKey.isPressed()) {
               if (!player.horizontalCollision && !(movedSq < 0.0012)) {
                  stuckWalkTicks = 0;
               } else {
                  stuckWalkTicks++;
                  if (stuckWalkTicks >= 5) {
                     BlockPos feet = player.getBlockPos();
                     if (path.isEmpty() && player.isOnGround() && canSafeJumpForwardStep(world, feet, Direction.fromHorizontalDegrees(walkYaw(client, player)), config)) {
                        BlockPos jumpStep = feet.offset(Direction.fromHorizontalDegrees(walkYaw(client, player))).up();
                        path.clear();
                        path.add(jumpStep);
                        detourYHoldTicks = Math.max(detourYHoldTicks, 25);
                        stuckWalkTicks = 0;
                        prevTickX = x;
                        prevTickZ = z;
                        return;
                     }

                     BlockPos blocker = findBlockingCollisionBlock(world, player, config);
                     if (blocker != null && !path.isEmpty()) {
                        BlockPos nextStep = path.peekFirst();
                        if (nextStep.getY() > feet.getY() && blocker.equals(nextStep.down())) {
                           blocker = null;
                        }
                     }

                     if (blocker != null) {
                        stuckBreakTarget = blocker;
                        stuckBreakTicks = 0;
                        stuckWalkTicks = 0;
                        releaseMovementKeys(client);
                     } else if (stuckWalkTicks >= 10) {
                        Direction facing = Direction.fromHorizontalDegrees(walkYaw(client, player));
                        if (player.isOnGround() && canSafeJumpForwardStep(world, feet, facing, config)) {
                           path.clear();
                           path.add(feet.offset(facing).up());
                           detourYHoldTicks = Math.max(detourYHoldTicks, 25);
                        } else {
                           double dcx = feet.getX() + 0.5 - player.getX();
                           double dcz = feet.getZ() + 0.5 - player.getZ();
                           if (dcx * dcx + dcz * dcz > 0.09 && isSafeFloor(world, feet.down(), config)) {
                              recenterTicks = 4;
                           }

                           path.clear();
                        }

                        stuckWalkTicks = 0;
                     }
                  }
               }
            }

            prevTickX = x;
            prevTickZ = z;
         }
      }
   }

   private static BlockPos findBlockingCollisionBlock(World world, ClientPlayerEntity player, AutoMinerConfig config) {
      BlockPos feet = player.getBlockPos();

      for (BlockPos selfPos : new BlockPos[]{feet.up(), feet}) {
         if (!selfPos.equals(feet) || isSafeFloor(world, feet.down(), config)) {
            BlockState st = world.getBlockState(selfPos);
            if (!isPassable(world, selfPos, st) && isSafeToBreak(world, selfPos, config)) {
               return selfPos.toImmutable();
            }
         }
      }

      double yawRad = Math.toRadians(walkYaw(MinecraftClient.getInstance(), player));
      double dirX = -Math.sin(yawRad);
      double dirZ = Math.cos(yawRad);
      Box probe = player.getBoundingBox().offset(dirX * 0.38, 0.05, dirZ * 0.38).expand(0.03, -0.05, 0.03);
      int minX = MathHelper.floor(probe.minX);
      int maxX = MathHelper.floor(probe.maxX);
      int minY = Math.max(feet.getY(), MathHelper.floor(probe.minY));
      int maxY = Math.min(feet.getY() + 1, MathHelper.floor(probe.maxY));
      int minZ = MathHelper.floor(probe.minZ);
      int maxZ = MathHelper.floor(probe.maxZ);
      BlockPos best = null;
      double bestScore = Double.MAX_VALUE;
      Vec3d eye = player.getEyePos();

      for (int y = maxY; y >= minY; y--) {
         for (int x = minX; x <= maxX; x++) {
            for (int z = minZ; z <= maxZ; z++) {
               BlockPos pos = new BlockPos(x, y, z);
               BlockState st = world.getBlockState(pos);
               if (!isPassable(world, pos, st) && isSafeToBreak(world, pos, config)) {
                  Vec3d center = Vec3d.ofCenter(pos);
                  if (!(eye.squaredDistanceTo(center) > 18.0625)) {
                     double dx = center.x - eye.x;
                     double dz = center.z - eye.z;
                     double dot = dx * dirX + dz * dirZ;
                     double score = eye.squaredDistanceTo(center) - dot * 1.5 - (y == feet.getY() + 1 ? 0.6 : 0.0);
                     if (score < bestScore) {
                        bestScore = score;
                        best = pos.toImmutable();
                     }
                  }
               }
            }
         }
      }

      if (best == null) {
         Vec3d end = eye.add(dirX * 2.2, -0.2, dirZ * 2.2);
         BlockHitResult hit = world.raycast(new RaycastContext(eye, end, ShapeType.OUTLINE, FluidHandling.NONE, player));
         if (hit.getType() == Type.BLOCK) {
            BlockPos hp = hit.getBlockPos();
            BlockState hs = world.getBlockState(hp);
            if (hp.getY() >= feet.getY()
               && hp.getY() <= feet.getY() + 1
               && (!isPassable(world, hp, hs) || isOutlineOnlySoftBlock(world, hp, hs))
               && isSafeToBreak(world, hp, config)) {
               best = hp.toImmutable();
            }
         }
      }

      return best;
   }

   private static boolean canSafeJumpForwardStep(World world, BlockPos feet, Direction dir, AutoMinerConfig config) {
      BlockPos step = feet.offset(dir).up();
      BlockPos ledge = step.down();
      if (isPassable(world, ledge, world.getBlockState(ledge))) {
         return false;
      } else {
         return !canStepBetween(world, feet, step, config)
            ? false
            : isPassable(world, feet.up(2), world.getBlockState(feet.up(2)))
               && isPassable(world, step, world.getBlockState(step))
               && isPassable(world, step.up(), world.getBlockState(step.up()));
      }
   }

   public static boolean isIgnoringPlayerRadar() {
      return stashPhase != StashPhase.NONE && stashPhase.ordinal() >= StashPhase.TP_BASE_SEND.ordinal();
   }

   private static boolean checkSafetyAndDisconnect(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config) {
      nearestPlayerName = null;
      nearestPlayerDist = Double.MAX_VALUE;
      nearestPlayerDy = 0;
      nearestPlayerInvisible = false;
      boolean ignoreRadar = isIgnoringPlayerRadar();
      if (!ignoreRadar) {
         for (AbstractClientPlayerEntity other : world.getPlayers()) {
            considerPlayerThreat(client, player, other, config);
         }

         for (Entity entity : world.getEntities()) {
            if (entity instanceof PlayerEntity other) {
               considerPlayerThreat(client, player, other, config);
            }
         }
      }

      if (!running && config.safetyOnlyWhileMining) {
         return false;
      } else {
         if (config.disconnectOnLowHealth && player.isAlive()) {
            float health = player.getHealth();
            float limitHp = config.minHealthHearts * 2.0F;
            if (health <= limitHp + 0.01F) {
               String reason = String.format(Locale.ROOT, "[AutoMiner] Niskie zdrowie: %.1f serc (limit: %.1f)", health / 2.0F, config.minHealthHearts);
               disconnectNow(client, reason);
               return true;
            }
         }

         if (config.disconnectOnPlayer && nearestPlayerName != null && !ignoreRadar) {
            if (nearestPlayerDist <= config.playerDisconnectRadius) {
               String invisTag = nearestPlayerInvisible ? " [NIEWIDZIALNY]" : "";
               String dyTag = nearestPlayerDy == 0 ? "" : String.format(Locale.ROOT, ", %+dy", nearestPlayerDy);
               String reason = String.format(
                  Locale.ROOT,
                  "[AutoMiner] Wykryto gracza %s%s (%.1fm%s <= %dm)",
                  nearestPlayerName,
                  invisTag,
                  nearestPlayerDist,
                  dyTag,
                  config.playerDisconnectRadius
               );
               disconnectNow(client, reason);
               return true;
            }

            if (running && nearestPlayerDist <= config.playerDisconnectRadius + 20.0 && tickCounter - lastWarningPingTick >= 40L) {
               lastWarningPingTick = tickCounter;
               client.getSoundManager().play(PositionedSoundInstance.ui(SoundEvents.BLOCK_NOTE_BLOCK_PLING, 1.6F));
            }
         }

         return false;
      }
   }

   private static void considerPlayerThreat(MinecraftClient client, ClientPlayerEntity self, PlayerEntity other, AutoMinerConfig config) {
      if (other != self && !other.isRemoved() && !other.getUuid().equals(self.getUuid())) {
         if (!config.ignoreNonTabPlayers || client.getNetworkHandler() == null || client.getNetworkHandler().getPlayerListEntry(other.getUuid()) != null) {
            double dist = self.distanceTo(other);
            if (dist < nearestPlayerDist) {
               nearestPlayerDist = dist;
               nearestPlayerName = other.getName().getString();
               nearestPlayerDy = (int)Math.round(other.getY() - self.getY());
               nearestPlayerInvisible = other.isInvisible();
            }
         }
      }
   }

   static void disconnectNow(MinecraftClient client, String reason) {
      lastDisconnectReason = reason;
      running = false;
      lastStatsTickMs = 0L;
      prevOreInvValid = false;
      state = State.IDLE;
      detail = "";
      veinQueue.clear();
      ignoredDropIds.clear();
      dropFailCount.clear();
      recentMinedOres.clear();
      pendingDropZones.clear();
      pendingDropZoneBornTick.clear();
      antiXrayWatch.clear();
      breakAttemptCount.clear();
      returnedSeen.clear();
      returnedPos = null;
      returnedUntil = 0L;
      breakAttemptExpiry.clear();
      recentFailedDirs.clear();
      Barrier.reset();
      borderBlockedDir = null;
      borderBlockedUntilTick = 0L;
      borderTriggerPos = null;
      sectorEscaping = false;
      escapingNationClaim = false;
      sectorEscapeTicks = 0;
      sectorClearTicks = 0;
      sectorEscapeTry = 0;
      nextSectorTurnTick = 0L;
      nextRotateDirTick = 0L;
      protectedHitsRecent = 0;
      lastProtectedHitTick = 0L;
      noBreakMiningTicks = 0;
      noBreakAnchorPos = null;
      consecutiveLateralDetours = 0;
      detourYHoldTicks = 0;
      waterEscapeTicks = 0;
      fallingPileCol = null;
      fallingPileHoldUntilTick = 0L;
      tempBlocked.clear();
      path.clear();
      miningPos = null;
      activeOreTarget = null;
      miningWasOre = false;
      miningOreType = null;
      miningWasFalling = false;
      miningWasOutlineSoft = false;
      miningTicks = 0;
      miningHitTicks = 0;
      recenterTicks = 0;
      cornerRecenterTicks = 0;
      cornerRecenterBlock = null;
      stuckRecoveryStage = 0;
      stuckBreakTarget = null;
      activeDropEntityId = -1;
      dropPickupTicks = 0;
      dropLeanTicks = 0;
      dropPathFailTicks = 0;
      dropWallLeanActive = false;
      dropPathIsFallback = false;
      antiXrayHoldTicks = 0;
      dropSpawnWaitTicks = 0;
      dropSpawnWaitBaseline = 0;
      dropSpawnWaitPos = null;
      prevTickNonJunkCount = -1;
      prevOreInvValid = false;
      aimActive = false;
      steadyTunnelMissTicks = 0;
      steadyTunnelFallback = false;
      lastFastTunnelTick = -100L;
      lastInstamineTunnelTick = -100L;
      if (eating) {
         finishEating(client);
      }

      repairSlot = -1;
      repairPhaseTicks = 0;
      repairCommandSent = false;
      sellPhase = SellPhase.NONE;
      sellPhaseTicks = 0;
      sellMovedCount = 0;
      sellAttemptsInRow = 0;
      koszAttemptsInRow = 0;
      sellInKoszMode = false;
      sellTriedSlots.clear();
      resetStashState();
      releaseControls(client);
      Text msg = Text.literal(reason);
      if (client.getNetworkHandler() != null && client.getNetworkHandler().getConnection() != null) {
         client.getNetworkHandler().getConnection().disconnect(msg);
      } else if (client.world != null) {
         client.world.disconnect(msg);
      }
   }

   private static boolean handleAutoEat(MinecraftClient client, ClientPlayerEntity player, AutoMinerConfig config) {
      if (!config.autoEat) {
         if (eating) {
            finishEating(client);
         }

         return false;
      } else {
         int foodLevel = player.getHungerManager().getFoodLevel();
         if (!eating) {
            if (foodLevel <= config.eatHungerThreshold && player.getHungerManager().isNotFull()) {
               if (isGoodFood(player.getOffHandStack())) {
                  startEating(client, player, Hand.OFF_HAND, -1);
                  return true;
               }

               int bestSlot = findBestFoodSlot(player);
               if (bestSlot >= 0) {
                  startEating(client, player, Hand.MAIN_HAND, bestSlot);
                  return true;
               }
            }

            return false;
         } else {
            eatTicks++;
            ItemStack currentFood = eatHand == Hand.OFF_HAND
               ? player.getOffHandStack()
               : (foodSlot >= 0 && foodSlot < 9 ? player.getInventory().getStack(foodSlot) : ItemStack.EMPTY);
            // Przy 18 życie już się odnawia, a kolejny kęs dla dwóch punktów to stracone półtorej sekundy.
            int enough = config.eatHungerThreshold >= 18 ? 20 : 18;
            if (foodLevel < enough && isEdibleFood(currentFood) && eatTicks <= 120) {
               state = State.EATING;
               detail = foodLevel + "/20";
               releaseMoveAndAttack(client);
               if (eatHand == Hand.MAIN_HAND && getSelectedSlot(player) != foodSlot) {
                  setSelectedSlot(client, player, foodSlot);
               }

               client.options.useKey.setPressed(true);
               if (!player.isUsingItem() && client.interactionManager != null) {
                  client.interactionManager.interactItem(player, eatHand);
               }

               return true;
            } else {
               finishEating(client);
               return false;
            }
         }
      }
   }

   private static void startEating(MinecraftClient client, ClientPlayerEntity player, Hand hand, int slot) {
      releaseMoveAndAttack(client);
      eating = true;
      eatHand = hand;
      foodSlot = slot;
      restoreSlot = getSelectedSlot(player);
      eatTicks = 0;
      if (hand == Hand.MAIN_HAND && slot >= 0) {
         setSelectedSlot(client, player, slot);
      }

      client.options.useKey.setPressed(true);
      if (client.interactionManager != null) {
         client.interactionManager.interactItem(player, hand);
      }

      state = State.EATING;
      detail = player.getHungerManager().getFoodLevel() + "/20";
   }

   private static boolean isPausedByScreen(MinecraftClient client, AutoMinerConfig config) {
      return client.currentScreen == null ? false : config == null || !config.mineInEsc || !(client.currentScreen instanceof GameMenuScreen);
   }

   private static void finishEating(MinecraftClient client) {
      eating = false;
      eatTicks = 0;
      client.options.useKey.setPressed(false);
      if (client.player != null && client.player.isUsingItem() && client.interactionManager != null) {
         client.interactionManager.stopUsingItem(client.player);
      }

      if (client.player != null && eatHand == Hand.MAIN_HAND && restoreSlot >= 0 && restoreSlot < 9) {
         setSelectedSlot(client, client.player, restoreSlot);
      }

      foodSlot = -1;
      restoreSlot = -1;
   }

   private static int findBestFoodSlot(ClientPlayerEntity player) {
      int bestSlot = -1;
      int bestScore = -1;

      for (int i = 0; i < 9; i++) {
         ItemStack stack = player.getInventory().getStack(i);
         if (isEdibleFood(stack)) {
            FoodComponent food = stack.get(DataComponentTypes.FOOD);
            if (food != null) {
               boolean bad = BAD_FOODS.contains(stack.getItem());
               int score = food.nutrition() * 10 + (bad ? 0 : 1000);
               if (score > bestScore) {
                  bestScore = score;
                  bestSlot = i;
               }
            }
         }
      }

      return bestSlot;
   }

   private static boolean isEdibleFood(ItemStack stack) {
      return !stack.isEmpty() && stack.get(DataComponentTypes.FOOD) != null;
   }

   private static boolean isGoodFood(ItemStack stack) {
      return isEdibleFood(stack) && !BAD_FOODS.contains(stack.getItem());
   }

   private static boolean handleAutoRepair(MinecraftClient client, ClientPlayerEntity player, AutoMinerConfig config) {
      if (!config.autoRepair) {
         repairSlot = -1;
         repairPhaseTicks = 0;
         repairCommandSent = false;
         return false;
      } else if (repairSlot >= 0) {
         ItemStack stack = player.getInventory().getStack(repairSlot);
         if (!needsRepair(stack, config)) {
            repairFails = 0;
            repairSlot = -1;
            repairPhaseTicks = 0;
            repairCommandSent = false;
            return false;
         } else {
            releaseControls(client);
            if (getSelectedSlot(player) != repairSlot) {
               setSelectedSlot(client, player, repairSlot);
            }

            state = State.REPAIRING;
            detail = "/repair";
            repairPhaseTicks++;
            if (!repairCommandSent && repairPhaseTicks >= 2 && client.getNetworkHandler() != null && tickCounter >= nextCommandTick) {
               client.getNetworkHandler().sendChatCommand("repair");
               repairCommandSent = true;
               // Gdy komenda nie działa, na przykład ma przerwę, kolejne próby są coraz rzadsze.
               nextRepairTick = tickCounter + Math.min(1200L, 100L << Math.min(4, repairFails));
               repairFails++;
               nextCommandTick = tickCounter + 45L;
            }

            if (repairCommandSent && repairPhaseTicks >= 9 || repairPhaseTicks >= 24) {
               repairSlot = -1;
               repairPhaseTicks = 0;
               repairCommandSent = false;
            }

            return true;
         }
      } else {
         int lowToolSlot = findLowDurabilityToolSlot(player, config);
         if (lowToolSlot < 0) {
            repairFails = 0;
            return false;
         } else {
            ItemStack lowStack = player.getInventory().getStack(lowToolSlot);
            int remaining = lowStack.getMaxDamage() - lowStack.getDamage();
            if (tickCounter >= nextRepairTick) {
               releaseControls(client);
               repairSlot = lowToolSlot;
               repairPhaseTicks = 0;
               repairCommandSent = false;
               setSelectedSlot(client, player, lowToolSlot);
               state = State.REPAIRING;
               detail = "/repair (" + remaining + ")";
               return true;
            } else if (remaining <= 3 && !hasHealthyPickaxe(player)) {
               releaseControls(client);
               state = State.REPAIRING;
               long secsLeft = Math.max(1L, (nextRepairTick - tickCounter + 19L) / 20L);
               detail = "czekam /repair (" + secsLeft + "s)";
               return true;
            } else {
               return false;
            }
         }
      }
   }

   private static int findLowDurabilityToolSlot(ClientPlayerEntity player, AutoMinerConfig config) {
      int held = getSelectedSlot(player);
      if (held >= 0 && held < 9) {
         ItemStack heldStack = player.getInventory().getStack(held);
         if (isMiningTool(heldStack) && needsRepair(heldStack, config)) {
            return held;
         }
      }

      for (int i = 0; i < 9; i++) {
         ItemStack stack = player.getInventory().getStack(i);
         if (stack.isIn(ItemTags.PICKAXES) && needsRepair(stack, config)) {
            return i;
         }
      }

      return -1;
   }

   private static boolean hasHealthyPickaxe(ClientPlayerEntity player) {
      for (int i = 0; i < 9; i++) {
         ItemStack stack = player.getInventory().getStack(i);
         if (stack.isIn(ItemTags.PICKAXES) && (!stack.isDamageable() || stack.getMaxDamage() - stack.getDamage() > 3)) {
            return true;
         }
      }

      return false;
   }

   private static boolean isMiningTool(ItemStack stack) {
      return !stack.isEmpty() && (stack.isIn(ItemTags.PICKAXES) || stack.isIn(ItemTags.SHOVELS));
   }

   private static boolean needsRepair(ItemStack stack, AutoMinerConfig config) {
      if (!stack.isEmpty() && stack.isDamageable() && stack.getDamage() > 0) {
         int max = stack.getMaxDamage();
         int remaining = max - stack.getDamage();
         int effectiveThreshold = Math.min(config.repairDurabilityThreshold, Math.max(5, max / 2));
         return remaining <= effectiveThreshold;
      } else {
         return false;
      }
   }

   /**
    * Po sprzedaży sprawdza, co wróciło. Ruda trafia do /kosz tylko wtedy, gdy ta sama sprzedaż przyjęła
    * coś innego. Bez tego zwykłe przycięcie serwera wyrzuciłoby diamenty.
    */
   private static void checkRefused(ClientPlayerEntity player) {
      refusedCheckTick = 0L;
      Map<Item, Integer> now = new HashMap<>();
      for (int i = 0; i < 36; i++) {
         ItemStack st = player.getInventory().getStack(i);
         now.merge(st.getItem(), st.getCount(), Integer::sum);
      }

      Set<Item> back = new HashSet<>();
      soldOffer.forEach((item, offered) -> {
         if (now.getOrDefault(item, 0) - soldOfferKept.getOrDefault(item, 0) >= offered) {
            back.add(item);
         }
      });
      if (back.size() < soldOffer.size()) {
         refusedItems.addAll(back);
         soldOffer.keySet().forEach(item -> {
            if (!back.contains(item)) {
               refusedItems.remove(item);
            }
         });
      }

      soldOffer.clear();
      trashLeftovers = back.stream().anyMatch(item -> refusedItems.contains(item));
   }

   private static void openTrash(MinecraftClient client) {
      releaseControls(client);
      client.getNetworkHandler().sendChatCommand("kosz");
      nextCommandTick = tickCounter + 45L;
      sellInKoszMode = true;
      sellPhase = SellPhase.WAITING_GUI;
      sellPhaseTicks = 0;
      sellGuiWaitTicks = 0;
      sellMovedCount = 0;
      sellTriedSlots.clear();
      state = State.SELLING;
      detail = "otwieram /kosz...";
   }

   /** Dość rud na kurs do skrzynki. Najpierw dokańcza to, co ma pod ręką, ale nie czeka na pełny ekwipunek. */
   private static boolean isStashDue(ClientPlayerEntity player, AutoMinerConfig config) {
      if (!config.autoStashGold || countStashOreStacks(player, config) < config.stashAtStacks) {
         stashDueTick = -1L;
         return false;
      }

      if (stashDueTick < 0L) {
         stashDueTick = tickCounter;
      }

      long waited = tickCounter - stashDueTick;
      boolean dropLeft = activeDropEntityId >= 0 || dropSpawnWaitTicks > 0;
      return tickCounter >= nextStashTick
         && tickCounter >= stashRetryTick
         && tickCounter >= nextCommandTick
         && player.isOnGround()
         && (veinQueue.isEmpty() || waited > 200L)
         && (!dropLeft || waited > 300L);
   }

   private static boolean checkInventoryFullOrSell(MinecraftClient client, ClientPlayerEntity player, AutoMinerConfig config) {
      if (refusedCheckTick > 0L && tickCounter >= refusedCheckTick) {
         checkRefused(player);
      }

      if (trashLeftovers && config.autoSellJunk && tickCounter >= nextSellTick && tickCounter >= nextCommandTick && client.getNetworkHandler() != null) {
         trashLeftovers = false;
         if (countTrashableJunkStacks(player, config) > 0) {
            openTrash(client);
            return true;
         }
      }

      if (isStashDue(player, config)) {
         startStashCycle(client, player, false);
         return true;
      }

      int emptySlots = countEmptyMainSlots(player);
      if (emptySlots > 1) {
         // Serwer oddaje to, czego nie kupił, chwilę po zamknięciu okna. Dopiero gdy miejsce
         // zostaje wolne na dłużej, sprzedaż naprawdę się udała i można ją kiedyś powtórzyć.
         if (++freeSpaceTicks >= 40) {
            stashFails = 0;
            sellAttemptsInRow = 0;
            koszAttemptsInRow = 0;
         }

         return false;
      } else {
         freeSpaceTicks = 0;
         boolean hasSellable = countSellableJunkStacks(player, config) > 0;
         boolean hasTrashJunk = countTrashableJunkStacks(player, config) > 0;
         int stashOreStacks = countStashOreStacks(player, config);
         if (config.autoSellJunk
            && hasSellable
            && sellAttemptsInRow < 1
            && tickCounter >= nextSellTick
            && tickCounter >= nextCommandTick
            && client.getNetworkHandler() != null) {
            releaseControls(client);
            client.getNetworkHandler().sendChatCommand("sell");
            nextCommandTick = tickCounter + 45L;
            sellInKoszMode = false;
            sellPhase = SellPhase.WAITING_GUI;
            sellPhaseTicks = 0;
            sellGuiWaitTicks = 0;
            sellMovedCount = 0;
            sellTriedSlots.clear();
            sellAttemptsInRow++;
            state = State.SELLING;
            detail = "otwieram /sell...";
            return true;
         } else {
            boolean sellFinishedOrSkipped = !config.autoSellJunk || !hasSellable || sellAttemptsInRow >= 1;
            if (config.autoSellJunk
               && sellFinishedOrSkipped
               && hasTrashJunk
               && koszAttemptsInRow < 2
               && tickCounter >= nextSellTick
               && tickCounter >= nextCommandTick
               && client.getNetworkHandler() != null) {
               openTrash(client);
               koszAttemptsInRow++;
               return true;
            } else {
               boolean sellAndKoszDone = sellFinishedOrSkipped && (!config.autoSellJunk || !hasTrashJunk || koszAttemptsInRow >= 2);
               if (!sellAndKoszDone
                  || !config.autoStashGold
                  || stashOreStacks < Math.min(8, config.stashAtStacks)
                  || tickCounter < nextStashTick
                  || tickCounter < nextCommandTick
                  || emptySlots != 0 && (!veinQueue.isEmpty() || activeDropEntityId >= 0 || dropSpawnWaitTicks > 0)) {
                  if (emptySlots != 0 || !config.disconnectOnFullInv) {
                     return false;
                  } else if (sellAndKoszDone && config.autoStashGold && stashOreStacks >= Math.min(8, config.stashAtStacks) && stashFails < 3) {
                     // Serwer nie przyjmuje komend jedna po drugiej, więc kurs rusza za chwilę.
                     releaseControls(client);
                     state = State.STASHING;
                     detail = "zaraz idę do skrzynki...";
                     return true;
                  } else if (sellAndKoszDone) {
                     disconnectNow(client, "[AutoMiner] Pełny ekwipunek, nie ma miejsca na rudy");
                     return true;
                  } else {
                     releaseControls(client);
                     state = State.SELLING;
                     detail = sellFinishedOrSkipped ? "czekam na /kosz..." : "czekam na /sell...";
                     return true;
                  }
               } else {
                  startStashCycle(client, player, false);
                  return true;
               }
            }
         }
      }
   }

   private static boolean handleActiveSell(MinecraftClient client, ClientPlayerEntity player, AutoMinerConfig config) {
      releaseControls(client);
      state = State.SELLING;
      sellPhaseTicks++;
      switch (sellPhase) {
         case WAITING_GUI:
            detail = sellInKoszMode ? "otwieram /kosz..." : "otwieram /sell...";
            int minSlots = sellInKoszMode ? 63 : 45;
            if (client.currentScreen instanceof HandledScreen<?> hs && hs.getScreenHandler().slots.size() >= minSlots) {
               sellGuiWaitTicks++;
               if (sellGuiWaitTicks >= 3) {
                  sellPhase = SellPhase.MOVING_JUNK;
                  sellPhaseTicks = 0;
                  sellMovedCount = 0;
                  sellTriedSlots.clear();
               }

               return true;
            } else {
               if (sellPhaseTicks > 45) {
                  sellPhase = SellPhase.NONE;
                  sellInKoszMode = false;
                  nextSellTick = tickCounter + 50L;
                  return false;
               }

               return true;
            }
         case MOVING_JUNK:
            if (!(client.currentScreen instanceof HandledScreen<?> hs)) {
               sellPhase = SellPhase.NONE;
               sellInKoszMode = false;
               nextSellTick = tickCounter + 40L;
               return false;
            } else {
               ScreenHandler handler = hs.getScreenHandler();
               int topSize = handler.slots.size() - 36;
               if (topSize >= 18 && client.interactionManager != null) {
                  if (sellPhaseTicks % 2 != 0) {
                     return true;
                  }

                  int areaEnd = sellInKoszMode ? topSize : topSize - 9;
                  boolean areaHasSpace = hasEmptySlotInRange(handler, 0, areaEnd);
                  Slot nextJunk = areaHasSpace && sellPhaseTicks <= 120
                     ? (sellInKoszMode ? findNextTrashSlotInHandler(handler, player, config) : findNextJunkSlotInHandler(handler, player, config))
                     : null;
                  if (nextJunk != null) {
                     sellTriedSlots.add(nextJunk.id);
                     client.interactionManager.clickSlot(handler.syncId, nextJunk.id, 0, SlotActionType.QUICK_MOVE, player);
                     sellMovedCount++;
                     detail = (sellInKoszMode ? "wyrzucam /kosz (" : "wrzucam (") + sellMovedCount + ")";
                     return true;
                  }

                  if (sellInKoszMode) {
                     sellPhase = SellPhase.WAIT_AFTER_CONFIRM;
                     sellPhaseTicks = 4;
                     detail = "zamykam /kosz...";
                  } else if (sellMovedCount > 0) {
                     sellPhase = SellPhase.WAIT_BEFORE_CONFIRM;
                     sellPhaseTicks = 0;
                     detail = "potwierdzam...";
                  } else {
                     player.closeHandledScreen();
                     sellPhase = SellPhase.NONE;
                     nextSellTick = tickCounter + 30L;
                  }

                  return true;
               }

               player.closeHandledScreen();
               sellPhase = SellPhase.NONE;
               sellInKoszMode = false;
               return false;
            }
         case WAIT_BEFORE_CONFIRM:
            if (client.currentScreen instanceof HandledScreen<?> hs) {
               if (sellPhaseTicks < 4) {
                  return true;
               }

               ScreenHandler handler = hs.getScreenHandler();
               int topSize = handler.slots.size() - 36;
               int confirmSlot = findSellConfirmSlot(handler, topSize);
               soldOffer.clear();
               for (int i = 0; i < topSize - 9; i++) {
                  ItemStack st = handler.getSlot(i).getStack();
                  if (!st.isEmpty()) {
                     soldOffer.merge(st.getItem(), st.getCount(), Integer::sum);
                  }
               }

               soldOfferKept.clear();
               for (int i = 0; i < 36; i++) {
                  ItemStack st = player.getInventory().getStack(i);
                  if (soldOffer.containsKey(st.getItem())) {
                     soldOfferKept.merge(st.getItem(), st.getCount(), Integer::sum);
                  }
               }

               refusedCheckTick = tickCounter + 40L;
               if (confirmSlot >= 0 && client.interactionManager != null) {
                  client.interactionManager.clickSlot(handler.syncId, confirmSlot, 0, SlotActionType.PICKUP, player);
                  detail = "sprzedaję...";
               }

               sellPhase = SellPhase.WAIT_AFTER_CONFIRM;
               sellPhaseTicks = 0;
               return true;
            }

            sellPhase = SellPhase.NONE;
            sellInKoszMode = false;
            nextSellTick = tickCounter + 30L;
            return false;
         case WAIT_AFTER_CONFIRM:
            detail = sellInKoszMode ? "opróżniam /kosz..." : "sprzedaję...";
            if (sellPhaseTicks < 8) {
               return true;
            }

            if (client.currentScreen instanceof HandledScreen) {
               player.closeHandledScreen();
            }

            sellPhase = SellPhase.NONE;
            sellInKoszMode = false;
            nextSellTick = tickCounter + 20L;
            return false;
         default:
            sellPhase = SellPhase.NONE;
            sellInKoszMode = false;
            return false;
      }
   }

   private static int countEmptyMainSlots(ClientPlayerEntity player) {
      int empty = 0;

      for (int i = 0; i < 36; i++) {
         if (player.getInventory().getStack(i).isEmpty()) {
            empty++;
         }
      }

      return empty;
   }

   private static boolean isSelectedOreStashItem(ItemStack stack, AutoMinerConfig config) {
      if (stack.isEmpty()) {
         return false;
      } else {
         Item item = stack.getItem();
         if (item instanceof BlockItem bi && config.isTargetOreBlock(bi.getBlock())) {
            return true;
         } else {
            OreType ore = oreTypeForDropItem(item);
            return ore != null && config.isOreSelected(ore);
         }
      }
   }

   private static boolean isTrashableJunkItem(ItemStack stack, AutoMinerConfig config) {
      if (stack.isEmpty() || stack.isDamageable() || stack.hasEnchantments()) {
         return false;
      } else if (stack.get(DataComponentTypes.FOOD) != null) {
         return false;
      } else if (isSelectedOreStashItem(stack, config)) {
         return false;
      } else {
         Item item = stack.getItem();
         return item instanceof BlockItem bi && config.isTargetOreBlock(bi.getBlock()) ? false : SELLABLE_JUNK.contains(item) || refusedItems.contains(item) && oreTypeForDropItem(item) != null;
      }
   }

   /** Miejsce ze stosem kamienia, który zostaje na mosty i zastawianie tunelu. -1: nie ma. */
   private static int spareBlocksSlot(ClientPlayerEntity player) {
      int best = -1;
      int most = 0;
      for (int i = 0; i < 36; i++) {
         ItemStack st = player.getInventory().getStack(i);
         if (MobGuard.isFiller(st) && !refusedItems.contains(st.getItem()) && st.getCount() > most) {
            most = st.getCount();
            best = i;
         }
      }

      return best;
   }

   private static int countTrashableJunkStacks(ClientPlayerEntity player, AutoMinerConfig config) {
      int count = 0;
      int spare = spareBlocksSlot(player);

      for (int i = 0; i < 36; i++) {
         if (i != spare && isTrashableJunkItem(player.getInventory().getStack(i), config)) {
            count++;
         }
      }

      return count;
   }

   private static Slot findNextTrashSlotInHandler(ScreenHandler handler, ClientPlayerEntity player, AutoMinerConfig config) {
      int spare = spareBlocksSlot(player);
      for (Slot slot : handler.slots) {
         if (slot.inventory == player.getInventory() && slot.getIndex() != spare && !sellTriedSlots.contains(slot.id) && isTrashableJunkItem(slot.getStack(), config)) {
            return slot;
         }
      }

      return null;
   }

   private static boolean isSellableItem(ItemStack stack, AutoMinerConfig config) {
      if (stack.isEmpty()) {
         return false;
      } else {
         Item item = stack.getItem();
         if (item instanceof BlockItem bi && config.isTargetOreBlock(bi.getBlock())) {
            return false;
         } else {
            OreType ore = oreTypeForDropItem(item);
            return ore != null ? !config.isOreSelected(ore) : SELLABLE_JUNK.contains(item);
         }
      }
   }

   private static int countStashOreStacks(ClientPlayerEntity player, AutoMinerConfig config) {
      int stacks = 0;

      for (int i = 0; i < 36; i++) {
         ItemStack stack = player.getInventory().getStack(i);
         if (isSelectedOreStashItem(stack, config)) {
            stacks++;
         }
      }

      return stacks;
   }

   private static int countSellableJunkStacks(ClientPlayerEntity player, AutoMinerConfig config) {
      int count = 0;
      int spare = spareBlocksSlot(player);

      for (int i = 0; i < 36; i++) {
         ItemStack stack = player.getInventory().getStack(i);
         if (i != spare && isSellableItem(stack, config)) {
            count++;
         }
      }

      return count;
   }

   private static boolean hasEmptySlotInRange(ScreenHandler handler, int startInclusive, int endExclusive) {
      int max = Math.min(endExclusive, handler.slots.size());

      for (int i = startInclusive; i < max; i++) {
         if (!handler.getSlot(i).hasStack()) {
            return true;
         }
      }

      return false;
   }

   private static Slot findNextJunkSlotInHandler(ScreenHandler handler, ClientPlayerEntity player, AutoMinerConfig config) {
      int spare = spareBlocksSlot(player);
      for (Slot slot : handler.slots) {
         if (slot.inventory == player.getInventory() && slot.getIndex() != spare && !sellTriedSlots.contains(slot.id)) {
            ItemStack stack = slot.getStack();
            if (isSellableItem(stack, config)) {
               return slot;
            }
         }
      }

      return null;
   }

   public static void triggerStashNow(MinecraftClient client) {
      if (client != null && client.player != null && client.world != null) {
         if (stashPhase != StashPhase.NONE) {
            notifyPlayer(client, "§b[AutoMiner] §eKurs już trwa.");
         } else if (countStashOreStacks(client.player, AutoMinerClient.getConfig()) == 0) {
            notifyPlayer(client, "§b[AutoMiner] §cBrak zaznaczonych rud w ekwipunku (użyj §f/am test §caby przetestować).");
         } else {
            startStashCycle(client, client.player, !running);
            notifyPlayer(client, "§b[AutoMiner] §eZaczynam kurs do skrzynki.");
         }
      }
   }

   public static void triggerTestStash(MinecraftClient client) {
      if (client != null && client.player != null && client.world != null) {
         if (stashPhase != StashPhase.NONE) {
            notifyPlayer(client, "§b[AutoMiner] §eKurs już trwa.");
         } else {
            if (client.currentScreen instanceof AutoMinerScreen) {
               client.setScreen(null);
            }

            startStashCycle(client, client.player, !running);
            notifyPlayer(client, "§b[AutoMiner] §ePróba: zapis kopalni, skrzynka i powrót.");
         }
      }
   }

   public static void triggerTestSaveHome(MinecraftClient client) {
      if (client != null && client.player != null && client.world != null) {
         if (stashPhase != StashPhase.NONE) {
            notifyPlayer(client, "§b[AutoMiner] §eKurs już trwa.");
         } else {
            if (client.currentScreen instanceof AutoMinerScreen) {
               client.setScreen(null);
            }

            startStashCycle(client, client.player, !running);
            stashSaveHomeOnly = true;
            notifyPlayer(client, "§b[AutoMiner] §eZapisuję kopalnię...");
         }
      }
   }

   public static void triggerTestReturnHome(MinecraftClient client) {
      if (client != null && client.player != null && client.world != null) {
         if (stashPhase != StashPhase.NONE) {
            notifyPlayer(client, "§b[AutoMiner] §eKurs już trwa.");
         } else {
            if (client.currentScreen instanceof AutoMinerScreen) {
               client.setScreen(null);
            }

            startStashCycle(client, client.player, !running);
            stashPhase = StashPhase.RETURN_HOME_SEND;
            stashPhaseTicks = 0;
            notifyPlayer(client, "§b[AutoMiner] §eWracam do kopalni...");
         }
      }
   }

   private static void resetStashState() {
      stashPhase = StashPhase.NONE;
      stashPhaseTicks = 0;
      stashGuiWaitTicks = 0;
      stashRetryCount = 0;
      stashMovedGoldCount = 0;
      stashLandedTicks = 0;
      stashInBase = false;
      stashStandalone = false;
      stashSaveHomeOnly = false;
      stashAfterDeath = false;
      stashSectorTransferred = false;
      stashTransferGraceUntilMs = 0L;
      stashPreTpPos = null;
      stashBaseSpawnPos = null;
      stashDropShaftPos = null;
      stashLastPlugPos = null;
      stashNextPlugBreakTick = 0L;
      stashChestPos = null;
      stashWalkPath.clear();
      stashTriedSlots.clear();
   }

   private static void startStashCycle(MinecraftClient client, ClientPlayerEntity player, boolean standalone) {
      releaseControls(client);
      cancelMining(client);
      aimActive = false;
      path.clear();
      Bridge.reset();
      plugPos = null;
      stashWalkPath.clear();
      stashTriedSlots.clear();
      stashStandalone = standalone;
      stashSaveHomeOnly = false;
      stashInBase = false;
      stashSectorTransferred = false;
      stashTransferGraceUntilMs = 0L;
      stashRetryCount = 0;
      stashMovedGoldCount = 0;
      stashLandedTicks = 0;
      stashGuiWaitTicks = 0;
      stashPreTpPos = player.getBlockPos().toImmutable();
      stashBaseSpawnPos = null;
      stashDropShaftPos = null;
      stashLastPlugPos = null;
      stashNextPlugBreakTick = 0L;
      stashChestPos = null;
      stashPhase = StashPhase.PREPARE_STAND_STILL;
      stashPhaseTicks = 0;
      state = State.STASHING;
      detail = "zapisuję dom " + AutoMinerClient.getConfig().mineHome + "...";
   }

   private static boolean handleActiveStash(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config) {
      state = State.STASHING;
      stashPhaseTicks++;
      switch (stashPhase) {
         case PREPARE_STAND_STILL:
            releaseControls(client);
            aimActive = false;
            detail = "zatrzymuję się...";
            boolean still = player.isOnGround() && player.getVelocity().horizontalLengthSquared() < 0.015;
            if (still && stashPhaseTicks >= 4 || stashPhaseTicks >= 22) {
               if (client.currentScreen instanceof HandledScreen) {
                  player.closeHandledScreen();
               }

               stashPhase = StashPhase.SAVE_HOME_SEND;
               stashPhaseTicks = 0;
            }

            return true;
         case SAVE_HOME_SEND:
            releaseControls(client);
            aimActive = false;
            detail = "zapisuję dom " + AutoMinerClient.getConfig().mineHome + "...";
            if (tickCounter < nextCommandTick) {
               return true;
            } else {
               if (client.getNetworkHandler() != null) {
                  client.getNetworkHandler().sendChatCommand("sethome");
                  nextCommandTick = tickCounter + 45L;
                  stashPhase = StashPhase.SAVE_HOME_GUI;
                  stashPhaseTicks = 0;
                  stashGuiWaitTicks = 0;
                  return true;
               }

               abortStash(client, "§b[AutoMiner] §cBrak połączenia przy /sethome.");
               return false;
            }
         case SAVE_HOME_GUI:
            releaseControls(client);
            aimActive = false;
            detail = "zapisuję dom " + AutoMinerClient.getConfig().mineHome + "...";
            if (client.currentScreen instanceof HandledScreen<?> hsx) {
               stashGuiWaitTicks++;
               if (stashGuiWaitTicks >= 4) {
                  ScreenHandler handler = hsx.getScreenHandler();
                  int slot = findHomeSlot(handler, config.mineHome);
                  if (slot >= 0 && client.interactionManager != null) {
                     client.interactionManager.clickSlot(handler.syncId, slot, 0, SlotActionType.PICKUP, player);
                     stashPhase = StashPhase.SAVE_HOME_CLOSE;
                     stashPhaseTicks = 0;
                     return true;
                  }
               }

               if (stashGuiWaitTicks > 30) {
                  String inside = describeMenu(client);
                  player.closeHandledScreen();
                  abortStash(client, "§b[AutoMiner] §cW menu /sethome nie ma domu " + config.mineHome + ". §7Jest w nim: " + inside);
                  return false;
               }

               return true;
            } else {
               if (stashPhaseTicks > 35) {
                  if (stashRetryCount < 1) {
                     stashRetryCount++;
                     stashPhase = StashPhase.SAVE_HOME_SEND;
                     stashPhaseTicks = 0;
                     return true;
                  }

                  abortStash(client, "§b[AutoMiner] §cKomenda /sethome nie otworzyła menu, więc kopalnia nie jest zapisana.");
                  return false;
               }

               return true;
            }
         case SAVE_HOME_CLOSE:
            releaseControls(client);
            aimActive = false;
            detail = "dom " + config.mineHome + " zapisany";
            mineHomeSaved = true;
            if (stashPhaseTicks < 8) {
               return true;
            } else {
               if (client.currentScreen instanceof HandledScreen) {
                  player.closeHandledScreen();
               }

               if (stashSaveHomeOnly) {
                  boolean wasStandalone = stashStandalone;
                  resetStashState();
                  notifyPlayer(client, "§b[AutoMiner] §aKopalnia zapisana w domu " + config.mineHome + ".");
                  anchorX = Double.NaN;
                  anchorTick = tickCounter;
                  if (wasStandalone && !running) {
                     state = State.IDLE;
                     detail = "";
                  }

                  return false;
               }

               stashRetryCount = 0;
               stashPhase = StashPhase.TP_BASE_SEND;
               stashPhaseTicks = 0;
               return true;
            }
         case TP_BASE_SEND:
            releaseControls(client);
            aimActive = false;
            if (tickCounter < nextCommandTick) {
               detail = "czekam na cooldown...";
               return true;
            }

            detail = config.baseHome > 0 ? "idę do domu " + config.baseHome + "..." : "tp /" + config.baseTpCommand + "...";
            if (client.getNetworkHandler() != null) {
               stashPreTpPos = player.getBlockPos().toImmutable();
               stashSectorTransferred = false;
               stashTransferGraceUntilMs = System.currentTimeMillis() + 20000L;
               client.getNetworkHandler().sendChatCommand(config.baseHome > 0 ? "home" : config.baseTpCommand);
               nextCommandTick = tickCounter + 45L;
               stashPhase = config.baseHome > 0 ? StashPhase.TP_BASE_GUI : StashPhase.TP_BASE_WAIT;
               stashPhaseTicks = 0;
               stashGuiWaitTicks = 0;
            }

            return true;
         case TP_BASE_GUI:
            releaseControls(client);
            aimActive = false;
            detail = "wybieram dom " + config.baseHome + "...";
            if (client.currentScreen instanceof HandledScreen<?> homes) {
               stashGuiWaitTicks++;
               int slot = stashGuiWaitTicks >= 4 ? findHomeSlot(homes.getScreenHandler(), config.baseHome) : -1;
               if (slot >= 0 && client.interactionManager != null) {
                  stashTransferGraceUntilMs = System.currentTimeMillis() + 20000L;
                  client.interactionManager.clickSlot(homes.getScreenHandler().syncId, slot, 0, SlotActionType.PICKUP, player);
                  stashPhase = StashPhase.TP_BASE_WAIT;
                  stashPhaseTicks = 0;
               } else if (stashGuiWaitTicks > 30) {
                  String inside = describeMenu(client);
                  player.closeHandledScreen();
                  abortStash(client, "§b[AutoMiner] §cW menu /home nie ma domu " + config.baseHome + ". §7Jest w nim: " + inside);
                  return false;
               }
            } else if (stashPhaseTicks > 35) {
               if (stashRetryCount++ < 1) {
                  stashPhase = StashPhase.TP_BASE_SEND;
                  stashPhaseTicks = 0;
               } else {
                  abortStash(client, "§b[AutoMiner] §cKomenda /home nie otworzyła menu domów. Kopię dalej.");
                  return false;
               }
            }

            return true;
         case TP_BASE_WAIT:
            releaseControls(client);
            aimActive = false;
            closeMenuAfterClick(client, player);
            int secsLeftx = Math.max(0, (110 - stashPhaseTicks) / 20);
            detail = "teleport do bazy (" + secsLeftx + "s)";
            boolean arrivedAtBase = stashSectorTransferred || stashPreTpPos != null && player.getBlockPos().getSquaredDistance(stashPreTpPos) > 100.0;
            if (arrivedAtBase) {
               stashSectorTransferred = false;
               stashTransferGraceUntilMs = 0L;
               stashInBase = true;
               stashBaseSpawnPos = player.getBlockPos().toImmutable();
               stashDropShaftPos = null;
               stashLastPlugPos = null;
               stashNextPlugBreakTick = 0L;
               stashChestPos = null;
               stashWalkPath.clear();
               stashLandedTicks = 0;
               stashRetryCount = 0;
               stashPhase = StashPhase.BASE_FIND_DROP;
               stashPhaseTicks = 0;
               return true;
            } else {
               if (stashPhaseTicks > 175) {
                  if (stashRetryCount < 1) {
                     stashRetryCount++;
                     stashPhase = StashPhase.TP_BASE_SEND;
                     stashPhaseTicks = 0;
                     return true;
                  }

                  abortStash(client, "§b[AutoMiner] §eTeleport do skrzynki się nie udał, kopię dalej.");
                  return false;
               }

               return true;
            }
         case BASE_FIND_DROP:
            detail = "schodzę szybem w dół...";
            if (stashPhaseTicks < 4) {
               releaseControls(client);
               return true;
            } else {
               boolean reachedShaftBottom = player.isTouchingWater()
                  || stashBaseSpawnPos != null && player.getY() < stashBaseSpawnPos.getY() - 25.0
                  || config.hasCustomStashChest && Math.abs(player.getBlockPos().getY() - config.stashChestY) <= 5;
               if (reachedShaftBottom) {
                  cancelMining(client);
                  releaseMovementKeys(client);
                  stashPhase = StashPhase.BASE_DESCEND;
                  stashPhaseTicks = 0;
                  stashLandedTicks = 0;
                  return true;
               } else {
                  if (config.hasCustomStashChest && Math.abs(config.stashChestY - player.getBlockPos().getY()) <= 3) {
                     BlockPos saved = new BlockPos(config.stashChestX, config.stashChestY, config.stashChestZ);
                     if (saved.getSquaredDistance(player.getBlockPos()) <= 576.0) {
                        stashChestPos = saved;
                        stashWalkPath.clear();
                        stashPhase = StashPhase.BASE_WALK_TO_CHEST;
                        stashPhaseTicks = 0;
                        return true;
                     }
                  }

                  if (stashDropShaftPos == null && config.hasShaft) {
                     BlockPos set = new BlockPos(config.shaftX, player.getBlockPos().getY(), config.shaftZ);
                     if (set.getSquaredDistance(player.getBlockPos()) <= 400.0) {
                        stashDropShaftPos = set;
                     }
                  }

                  if (stashDropShaftPos == null) {
                     BlockPos searchOrigin = stashBaseSpawnPos != null ? stashBaseSpawnPos : player.getBlockPos();
                     stashDropShaftPos = findBaseDropShaft(world, searchOrigin);
                  }

                  if (stashDropShaftPos == null) {
                     if (stashPhaseTicks < 35) {
                        releaseControls(client);
                        return true;
                     }

                     BlockPos nearChest = findBestBaseChest(world, player.getBlockPos(), config);
                     if (nearChest != null && Math.abs(nearChest.getY() - player.getBlockPos().getY()) <= 3) {
                        stashChestPos = nearChest;
                        stashWalkPath.clear();
                        stashPhase = StashPhase.BASE_WALK_TO_CHEST;
                        stashPhaseTicks = 0;
                        return true;
                     }

                     if (stashPhaseTicks > 55) {
                        notifyPlayer(client, "§b[AutoMiner] §cNie ma skrzynki przy domu. §7Spójrz na nią i kliknij „Zaznacz tę, na którą patrzę” w zakładce Baza.");
                        stashPhase = StashPhase.RETURN_HOME_SEND;
                        stashPhaseTicks = 0;
                     }

                     return true;
                  }

                  double dx = stashDropShaftPos.getX() + 0.5 - player.getX();
                  double dz = stashDropShaftPos.getZ() + 0.5 - player.getZ();
                  double dSq = dx * dx + dz * dz;
                  boolean inShaftCell = player.getBlockPos().getX() == stashDropShaftPos.getX() && player.getBlockPos().getZ() == stashDropShaftPos.getZ();
                  if (!inShaftCell && dSq > 0.05) {
                     cancelMining(client);
                     Vec3d target = new Vec3d(stashDropShaftPos.getX() + 0.5, player.getEyeY(), stashDropShaftPos.getZ() + 0.5);
                     aimToward(player, target, 18.0F, 520.0F);
                     float yawErr = Math.abs(MathHelper.wrapDegrees(aimTargetYaw - player.getYaw()));
                     client.options.attackKey.setPressed(false);
                     client.options.useKey.setPressed(false);
                     client.options.sprintKey.setPressed(false);
                     client.options.jumpKey.setPressed(false);
                     client.options.sneakKey.setPressed(dSq < 0.25);
                     client.options.backKey.setPressed(false);
                     client.options.leftKey.setPressed(false);
                     client.options.rightKey.setPressed(false);
                     client.options.forwardKey.setPressed(yawErr < 45.0F);
                  } else {
                     releaseMovementKeys(client);
                     if (stashLastPlugPos != null) {
                        BlockState lastSt = world.getBlockState(stashLastPlugPos);
                        if (lastSt.isAir() || lastSt.getCollisionShape(world, stashLastPlugPos).isEmpty()) {
                           client.options.attackKey.setPressed(false);
                           stashLastPlugPos = null;
                           stashNextPlugBreakTick = tickCounter + 25L;
                        }
                     }

                     int curFeetY = player.getBlockPos().getY();
                     int minPlugY = curFeetY - 4;
                     BlockPos plugToBreak = null;

                     for (int y = curFeetY; y >= minPlugY; y--) {
                        BlockPos candPlug = new BlockPos(stashDropShaftPos.getX(), y, stashDropShaftPos.getZ());
                        BlockState candState = world.getBlockState(candPlug);
                        if (!candState.isAir() && !candState.getCollisionShape(world, candPlug).isEmpty()) {
                           if (isBaseShaftPlugBlock(world, candPlug, candState)) {
                              plugToBreak = candPlug;
                           }
                           break;
                        }
                     }

                     if (plugToBreak != null) {
                        if (tickCounter >= stashNextPlugBreakTick && player.isOnGround()) {
                           detail = "patrzę w dół i kopię cobblestoniarki...";
                           stashLastPlugPos = plugToBreak.toImmutable();
                           mineBaseShaftPlug(client, player, world, plugToBreak);
                        } else {
                           client.options.attackKey.setPressed(false);
                           aimAngles(player.getYaw(), 90.0F, 34.0F, 860.0F);
                           detail = tickCounter < stashNextPlugBreakTick ? "czekam na 2. blok..." : "spadam na 2. blok...";
                        }
                     } else {
                        cancelMining(client);
                        aimAngles(player.getYaw(), 90.0F, 34.0F, 860.0F);
                        if (dSq > 0.01) {
                           float nudgeYaw = (float)(Math.toDegrees(Math.atan2(dz, dx)) - 90.0);
                           aimAngles(nudgeYaw, 90.0F, 34.0F, 860.0F);
                           float yawErr = Math.abs(MathHelper.wrapDegrees(nudgeYaw - player.getYaw()));
                           client.options.forwardKey.setPressed(yawErr < 45.0F);
                        }
                     }
                  }

                  boolean reachedBottomAfter = player.isTouchingWater()
                     || stashBaseSpawnPos != null && player.getY() < stashBaseSpawnPos.getY() - 25.0
                     || config.hasCustomStashChest && Math.abs(player.getBlockPos().getY() - config.stashChestY) <= 5;
                  if (reachedBottomAfter) {
                     cancelMining(client);
                     releaseMovementKeys(client);
                     stashPhase = StashPhase.BASE_DESCEND;
                     stashPhaseTicks = 0;
                     stashLandedTicks = 0;
                     return true;
                  }

                  if (stashPhaseTicks > 300) {
                     cancelMining(client);
                     releaseMovementKeys(client);
                     stashPhase = StashPhase.RETURN_HOME_SEND;
                     stashPhaseTicks = 0;
                  }

                  return true;
               }
            }
         case BASE_DESCEND:
            detail = "zjeżdżam na dół...";
            releaseControls(client);
            aimActive = false;
            boolean dropped = stashBaseSpawnPos == null || player.getBlockPos().getY() <= stashBaseSpawnPos.getY() - 10 || player.isTouchingWater();
            boolean settled = (player.isOnGround() || player.isTouchingWater()) && Math.abs(player.getVelocity().y) < 0.14;
            if (dropped && settled) {
               stashLandedTicks++;
               if (stashLandedTicks >= 3) {
                  stashChestPos = null;
                  stashWalkPath.clear();
                  stashPhase = StashPhase.BASE_WALK_TO_CHEST;
                  stashPhaseTicks = 0;
                  return true;
               }
            } else {
               stashLandedTicks = 0;
            }

            if (stashPhaseTicks > 140) {
               stashPhase = StashPhase.BASE_WALK_TO_CHEST;
               stashPhaseTicks = 0;
            }

            return true;
         case BASE_WALK_TO_CHEST:
            detail = "idę do skrzynki na złoto...";
            client.options.attackKey.setPressed(false);
            client.options.useKey.setPressed(false);
            if (stashChestPos == null || !isChestLikeBlock(world.getBlockState(stashChestPos).getBlock())) {
               stashChestPos = findBestBaseChest(world, player.getBlockPos(), config);
               stashWalkPath.clear();
            }

            if (stashChestPos == null) {
               if (stashPhaseTicks > 30) {
                  releaseControls(client);
                  notifyPlayer(client, "§b[AutoMiner] §cNie ma skrzynki przy domu. §7Spójrz na nią i kliknij „Zaznacz tę, na którą patrzę” w zakładce Baza.");
                  stashPhase = StashPhase.RETURN_HOME_SEND;
                  stashPhaseTicks = 0;
               }

               return true;
            } else {
               Vec3d chestCenterx = Vec3d.ofCenter(stashChestPos);
               double distSq = player.getEyePos().squaredDistanceTo(chestCenterx);
               double horizSq = Math.pow(chestCenterx.x - player.getX(), 2.0) + Math.pow(chestCenterx.z - player.getZ(), 2.0);
               if (distSq <= 9.610000000000001 && horizSq <= 5.522500000000001 && canSeeBaseChest(world, player, stashChestPos)) {
                  releaseMovementKeys(client);
                  stashWalkPath.clear();
                  stashRetryCount = 0;
                  stashPhase = StashPhase.BASE_OPEN_CHEST;
                  stashPhaseTicks = 0;
                  return true;
               }

               if (stashWalkPath.isEmpty() || stashPhaseTicks % 20 == 0) {
                  List<BlockPos> found = findBaseWalkPath(world, player.getBlockPos(), stashChestPos);
                  stashWalkPath.clear();
                  if (found != null) {
                     stashWalkPath.addAll(found);
                  }
               }

               if (!stashWalkPath.isEmpty()) {
                  BlockPos feet = player.getBlockPos();

                  while (!stashWalkPath.isEmpty()) {
                     BlockPos peek = stashWalkPath.peek();
                     double dx = peek.getX() + 0.5 - player.getX();
                     double dz = peek.getZ() + 0.5 - player.getZ();
                     boolean yReached = peek.getY() > feet.getY() ? feet.getY() >= peek.getY() : Math.abs(peek.getY() - feet.getY()) <= 1;
                     if (!(dx * dx + dz * dz < 0.22) || !yReached) {
                        break;
                     }

                     stashWalkPath.poll();
                  }
               }

               Vec3d walkTarget = !stashWalkPath.isEmpty()
                  ? new Vec3d(stashWalkPath.peek().getX() + 0.5, player.getEyeY(), stashWalkPath.peek().getZ() + 0.5)
                  : new Vec3d(chestCenterx.x, player.getEyeY(), chestCenterx.z);
               aimToward(player, walkTarget, 18.0F, 520.0F);
               float yawErr = Math.abs(MathHelper.wrapDegrees(aimTargetYaw - player.getYaw()));
               boolean stepUpWater = player.isTouchingWater()
                  && (
                     player.horizontalCollision
                        || !stashWalkPath.isEmpty() && stashWalkPath.peek().getY() > player.getBlockPos().getY()
                        || player.getY() < stashChestPos.getY() - 2 - 0.05
                  );
               boolean needJump = !stashWalkPath.isEmpty() && stashWalkPath.peek().getY() > player.getBlockPos().getY()
                  || stepUpWater
                  || player.horizontalCollision
                     && player.isOnGround()
                     && world.getBlockState(player.getBlockPos().up(2)).getCollisionShape(world, player.getBlockPos().up(2)).isEmpty();
               client.options.forwardKey.setPressed(yawErr < 50.0F);
               client.options.sprintKey.setPressed(false);
               client.options.sneakKey.setPressed(false);
               client.options.backKey.setPressed(false);
               client.options.leftKey.setPressed(false);
               client.options.rightKey.setPressed(false);
               client.options.jumpKey.setPressed(needJump);
               if (stashPhaseTicks > 200) {
                  releaseMovementKeys(client);
                  if (distSq <= 21.159999999999997) {
                     stashPhase = StashPhase.BASE_OPEN_CHEST;
                  } else {
                     stashPhase = StashPhase.RETURN_HOME_SEND;
                  }

                  stashPhaseTicks = 0;
               }

               return true;
            }
         case BASE_OPEN_CHEST:
            detail = "otwieram skrzynkę...";
            releaseMovementKeys(client);
            client.options.attackKey.setPressed(false);
            client.options.sneakKey.setPressed(false);
            if (stashChestPos == null) {
               stashPhase = StashPhase.RETURN_HOME_SEND;
               stashPhaseTicks = 0;
               return true;
            } else {
               Vec3d chestCenter = Vec3d.ofCenter(stashChestPos);
               aimToward(player, chestCenter, 20.0F, 540.0F);
               if (client.currentScreen instanceof HandledScreen) {
                  stashPhase = StashPhase.BASE_DEPOSIT_GOLD;
                  stashPhaseTicks = 0;
                  stashGuiWaitTicks = 0;
                  stashTriedSlots.clear();
                  return true;
               } else {
                  BlockHitResult hit = null;
                  if (client.crosshairTarget instanceof BlockHitResult bhr
                     && bhr.getType() == Type.BLOCK
                     && isSameOrTwinChest(world, bhr.getBlockPos(), stashChestPos)) {
                     hit = bhr;
                  } else if (stashPhaseTicks >= 12) {
                     HitResult ray = world.raycast(new RaycastContext(player.getEyePos(), chestCenter, ShapeType.OUTLINE, FluidHandling.NONE, player));
                     if (ray instanceof BlockHitResult bhr && bhr.getType() == Type.BLOCK && isSameOrTwinChest(world, bhr.getBlockPos(), stashChestPos)) {
                        hit = bhr;
                     } else if (stashPhaseTicks >= 18) {
                        Direction side = Direction.getFacing(player.getX() - chestCenter.x, player.getEyeY() - chestCenter.y, player.getZ() - chestCenter.z);
                        hit = new BlockHitResult(chestCenter, side, stashChestPos, false);
                     }
                  }

                  if (hit != null && client.interactionManager != null) {
                     client.interactionManager.interactBlock(player, Hand.MAIN_HAND, hit);
                     player.swingHand(Hand.MAIN_HAND);
                     stashPhase = StashPhase.BASE_DEPOSIT_GOLD;
                     stashPhaseTicks = 0;
                     stashGuiWaitTicks = 0;
                     stashTriedSlots.clear();
                     return true;
                  }

                  if (stashPhaseTicks > 40) {
                     stashPhase = StashPhase.RETURN_HOME_SEND;
                     stashPhaseTicks = 0;
                  }

                  return true;
               }
            }
         case BASE_DEPOSIT_GOLD:
            releaseControls(client);
            aimActive = false;
            if (client.currentScreen instanceof HandledScreen<?> hs) {
               stashGuiWaitTicks++;
               if (stashGuiWaitTicks < 4) {
                  detail = "odkładam rudy...";
                  return true;
               } else if (stashPhaseTicks % 2 != 0) {
                  return true;
               } else {
                  ScreenHandler handler = hs.getScreenHandler();
                  int topSize = handler.slots.size() - 36;
                  if (topSize >= 9 && client.interactionManager != null) {
                     Slot stashSlot = findNextStashOreSlotForChest(handler, player, config, topSize);
                     if (stashSlot != null && stashPhaseTicks <= 140) {
                        stashTriedSlots.add(stashSlot.id);
                        client.interactionManager.clickSlot(handler.syncId, stashSlot.id, 0, SlotActionType.QUICK_MOVE, player);
                        stashMovedGoldCount++;
                        detail = "odkładam rudy (" + stashMovedGoldCount + ")";
                        return true;
                     }

                     player.closeHandledScreen();
                     stashRetryCount = 0;
                     stashPhase = StashPhase.RETURN_HOME_SEND;
                     stashPhaseTicks = 0;
                     return true;
                  }

                  player.closeHandledScreen();
                  stashPhase = StashPhase.RETURN_HOME_SEND;
                  stashPhaseTicks = 0;
                  return true;
               }
            } else {
               detail = "czekam na skrzynkę...";
               if (stashPhaseTicks > 25) {
                  if (stashRetryCount < 2) {
                     stashRetryCount++;
                     stashPhase = StashPhase.BASE_OPEN_CHEST;
                     stashPhaseTicks = 0;
                     return true;
                  }

                  stashPhase = StashPhase.RETURN_HOME_SEND;
                  stashPhaseTicks = 0;
               }

               return true;
            }
         case RETURN_HOME_SEND:
            releaseControls(client);
            aimActive = false;
            detail = "wracam do domu " + config.mineHome + "...";
            if (stashPhaseTicks >= 6 && tickCounter >= nextCommandTick) {
               if (client.currentScreen instanceof HandledScreen) {
                  player.closeHandledScreen();
               }

               if (client.getNetworkHandler() != null) {
                  stashPreTpPos = player.getBlockPos().toImmutable();
                  client.getNetworkHandler().sendChatCommand("home");
                  nextCommandTick = tickCounter + 45L;
                  stashPhase = StashPhase.RETURN_HOME_GUI;
                  stashPhaseTicks = 0;
                  stashGuiWaitTicks = 0;
               }

               return true;
            }

            return true;
         case RETURN_HOME_GUI:
            releaseControls(client);
            aimActive = false;
            detail = "wybieram dom " + config.mineHome + "...";
            if (client.currentScreen instanceof HandledScreen<?> hs) {
               stashGuiWaitTicks++;
               if (stashGuiWaitTicks >= 4) {
                  ScreenHandler handler = hs.getScreenHandler();
                  int slot = findHomeSlot(handler, config.mineHome);
                  if (slot >= 0 && client.interactionManager != null) {
                     stashPreTpPos = player.getBlockPos().toImmutable();
                     stashSectorTransferred = false;
                     stashTransferGraceUntilMs = System.currentTimeMillis() + 20000L;
                     client.interactionManager.clickSlot(handler.syncId, slot, 0, SlotActionType.PICKUP, player);
                     stashPhase = StashPhase.RETURN_HOME_WAIT_TP;
                     stashPhaseTicks = 0;
                     return true;
                  }
               }

               if (stashGuiWaitTicks > 30) {
                  player.closeHandledScreen();
                  if (stashRetryCount < 1) {
                     stashRetryCount++;
                     stashPhase = StashPhase.RETURN_HOME_SEND;
                     stashPhaseTicks = 0;
                     return true;
                  }

                  finishStashCycle(client, false);
                  return false;
               }

               return true;
            } else {
               if (stashPhaseTicks > 35) {
                  if (stashRetryCount < 1) {
                     stashRetryCount++;
                     stashPhase = StashPhase.RETURN_HOME_SEND;
                     stashPhaseTicks = 0;
                     return true;
                  }

                  finishStashCycle(client, false);
                  return false;
               }

               return true;
            }
         case RETURN_HOME_WAIT_TP:
            releaseControls(client);
            aimActive = false;
            closeMenuAfterClick(client, player);
            int secsLeft = Math.max(0, (110 - stashPhaseTicks) / 20);
            detail = "powrót do kopalni (" + secsLeft + "s)";
            boolean returnedHome = stashSectorTransferred || stashPreTpPos != null && player.getBlockPos().getSquaredDistance(stashPreTpPos) > 100.0;
            if (returnedHome) {
               stashSectorTransferred = false;
               stashTransferGraceUntilMs = 0L;
               stashInBase = false;
               stashPhase = StashPhase.RETURN_SETTLE;
               stashPhaseTicks = 0;
               return true;
            } else {
               if (stashPhaseTicks > 180) {
                  if (stashRetryCount < 1) {
                     stashRetryCount++;
                     stashPhase = StashPhase.RETURN_HOME_SEND;
                     stashPhaseTicks = 0;
                     return true;
                  }

                  finishStashCycle(client, false);
                  return false;
               }

               return true;
            }
         case RETURN_SETTLE:
            releaseControls(client);
            aimActive = false;
            detail = "wracam do kopania...";
            if (stashPhaseTicks < 10) {
               return true;
            }

            finishStashCycle(client, true);
            return false;
         default:
            resetStashState();
            return false;
      }
   }

   private static void abortStash(MinecraftClient client, String chatMsg) {
      releaseControls(client);
      boolean wasStandalone = stashStandalone;
      resetStashState();
      nextStashTick = tickCounter + 200L;
      stashRetryTick = tickCounter + 3600L;
      stashFails++;
      if (chatMsg != null) {
         notifyPlayer(client, chatMsg);
      }

      if (wasStandalone && !running) {
         state = State.IDLE;
         detail = "";
      }
   }

   private static void finishStashCycle(MinecraftClient client, boolean returnedToMine) {
      releaseControls(client);
      boolean wasStandalone = stashStandalone;
      int moved = stashMovedGoldCount;
      boolean leftInBase = stashInBase && !returnedToMine;
      boolean afterDeath = stashAfterDeath;
      stashFails = moved > 0 ? 0 : stashFails + 1;
      resetStashState();
      nextStashTick = tickCounter + 240L;
      // Pełna skrzynka albo brak dojścia: następny kurs dopiero po chwili, chyba że skończy się miejsce.
      stashRetryTick = moved > 0 ? 0L : tickCounter + 3600L;
      path.clear();
      veinQueue.clear();
      tempBlocked.clear();
      sellAttemptsInRow = 0;
      anchorX = Double.NaN;
      anchorTick = tickCounter;
      if (returnedToMine) {
         notifyPlayer(client, afterDeath ? "§b[AutoMiner] §aWracam do kopania po śmierci." : "§b[AutoMiner] §aOdłożone stosy: " + moved + ". Kopię dalej.");
      } else if (running && (leftInBase || afterDeath)) {
         // Poza kopalnia nie wolno kopac: to baza albo spawn.
         stop(client, "§b[AutoMiner] §cPowrót do domu " + AutoMinerClient.getConfig().mineHome + " się nie udał. Kopanie zatrzymane.");
         return;
      } else {
         notifyPlayer(client, "§b[AutoMiner] §eKurs zakończony bez powrotu przez /home.");
      }

      if (wasStandalone && !running) {
         state = State.IDLE;
         detail = "";
      }
   }

   /** Szuka domu o tym numerze. Bez pewności zwraca -1, bo /sethome nadpisałby zły dom. */
   private static int findHomeSlot(ScreenHandler handler, int number) {
      int topSize = handler.slots.size() - 36;
      List<Integer> named = new ArrayList<>();
      List<Integer> wool = new ArrayList<>();
      List<Integer> beds = new ArrayList<>();

      for (int i = 0; i < topSize; i++) {
         ItemStack st = handler.getSlot(i).getStack();
         if (st.isEmpty() || isFillerPane(st.getItem())) {
            continue;
         }

         if (HomeNumbers.first(st.getName().getString()) == number) {
            named.add(i);
         }

         if (st.isIn(ItemTags.WOOL)) {
            wool.add(i);
         } else if (st.isIn(ItemTags.BEDS)) {
            beds.add(i);
         }
      }

      return HomeNumbers.pick(named, wool, beds, number);
   }

   /** Nazwy z otwartego menu, żeby było wiadomo, czemu nie ma w nim domu. */
   private static String describeMenu(MinecraftClient client) {
      if (!(client.currentScreen instanceof HandledScreen<?> hs)) {
         return "nic";
      }

      StringBuilder out = new StringBuilder();
      ScreenHandler handler = hs.getScreenHandler();

      for (int i = 0; i < handler.slots.size() - 36 && out.length() < 160; i++) {
         ItemStack st = handler.getSlot(i).getStack();
         if (!st.isEmpty() && !isFillerPane(st.getItem())) {
            out.append(out.isEmpty() ? "" : ", ").append(st.getName().getString());
         }
      }

      return out.isEmpty() ? "nic" : out.toString();
   }

   private static void closeMenuAfterClick(MinecraftClient client, ClientPlayerEntity player) {
      if (stashPhaseTicks == 8 && client.currentScreen instanceof HandledScreen) {
         player.closeHandledScreen();
      }
   }

   /** Po śmierci odradza postać i wraca do domu z kopalnią. true: kopanie musi poczekać. */
   private static boolean handleDeath(MinecraftClient client, ClientPlayerEntity player, AutoMinerConfig config) {
      if (player.isDead() || player.getHealth() <= 0.0F) {
         if (!running) {
            return false;
         }

         if (!config.returnAfterDeath || !mineHomeSaved) {
            stop(client, "§b[AutoMiner] §cPostać zginęła. Kopanie zatrzymane." + (config.returnAfterDeath ? " §7Kopalnia nie była jeszcze zapisana." : ""));
            return true;
         }

         if (!diedWhileMining) {
            diedWhileMining = true;
            deathTicks = 0;
            Bridge.reset();
            plugPos = null;
            oreMemory.clear();
            releaseControls(client);
            resetStashState();
            sellPhase = SellPhase.NONE;
            veinQueue.clear();
            path.clear();
            aimActive = false;
            state = State.STASHING;
            detail = "odradzam się...";
         }

         if (++deathTicks % 40 == 20) {
            player.requestRespawn();
         }

         return true;
      } else if (diedWhileMining) {
         detail = "wracam po śmierci...";
         if (++deathTicks < 60) {
            releaseControls(client);
            return true;
         }

         diedWhileMining = false;
         startStashCycle(client, player, false);
         stashAfterDeath = true;
         stashInBase = true;
         stashPhase = StashPhase.RETURN_HOME_SEND;
         stashPhaseTicks = 0;
      }

      return false;
   }

   private static boolean isBaseShaftPlugBlock(World world, BlockPos pos, BlockState st) {
      if (!st.isAir() && !isDangerousBlock(st) && st.getFluidState().isEmpty()) {
         if (st.getHardness(world, pos) < 0.0F) {
            return false;
         } else {
            Block b = st.getBlock();
            return b != Blocks.OBSIDIAN
               && b != Blocks.CRYING_OBSIDIAN
               && b != Blocks.RESPAWN_ANCHOR
               && b != Blocks.ENDER_CHEST
               && !(b instanceof ChestBlock)
               && !(b instanceof BarrelBlock)
               && !(b instanceof ShulkerBoxBlock)
               && !(b instanceof HopperBlock)
               && !(b instanceof TrapdoorBlock);
         }
      } else {
         return false;
      }
   }

   private static void mineBaseShaftPlug(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, BlockPos plugPos) {
      BlockState st = world.getBlockState(plugPos);
      if (st.isAir() || !isBaseShaftPlugBlock(world, plugPos, st)) {
         client.options.attackKey.setPressed(false);
      } else if (selectBestTool(client, player, st, false)) {
         toolSwitchPauseTicks = 1;
         client.options.attackKey.setPressed(false);
      } else {
         aimAngles(player.getYaw(), 90.0F, 34.0F, 860.0F);
         if (toolSwitchPauseTicks <= 0 && !(player.getPitch() < 86.0F)) {
            if (aimedAt(client, player) instanceof BlockHitResult bhr
               && bhr.getType() == Type.BLOCK) {
               BlockPos hitPos = bhr.getBlockPos();
               BlockState hitState = world.getBlockState(hitPos);
               boolean inShaftColumn = hitPos.getX() == plugPos.getX() && hitPos.getZ() == plugPos.getZ() && hitPos.getY() <= player.getBlockPos().getY();
               boolean okToHit = inShaftColumn && isBaseShaftPlugBlock(world, hitPos, hitState) || isOutlineOnlySoftBlock(world, hitPos, hitState);
               if (!okToHit) {
                  client.options.attackKey.setPressed(false);
               } else {
                  mayBreak.clear();
                  mayBreak.add(hitPos.toImmutable());
                  if (client.currentScreen == null && client.mouse.isCursorLocked()) {
                     client.options.attackKey.setPressed(true);
                  } else if (client.interactionManager != null) {
                     client.options.attackKey.setPressed(false);
                     if (client.interactionManager.updateBlockBreakingProgress(hitPos, bhr.getSide())) {
                        player.swingHand(Hand.MAIN_HAND);
                     }
                  }
               }
            } else {
               client.options.attackKey.setPressed(false);
            }
         } else {
            client.options.attackKey.setPressed(false);
         }
      }
   }

   private static BlockPos findBaseDropShaft(ClientWorld world, BlockPos origin) {
      BlockPos best = null;
      double bestDistSq = Double.MAX_VALUE;

      for (int dx = -6; dx <= 6; dx++) {
         for (int dz = -6; dz <= 6; dz++) {
            BlockPos col = origin.add(dx, 0, dz);
            if (isBaseWalkableAir(world, col) && isBaseWalkableAir(world, col.up())) {
               int dropDepth = 0;
               int plugCount = 0;
               boolean safeLanding = false;
               int dy = 1;

               while (dy <= 80) {
                  BlockPos p = col.down(dy);
                  BlockState st = world.getBlockState(p);
                  if (!st.isOf(Blocks.LAVA) && !st.getFluidState().isIn(FluidTags.LAVA)) {
                     if (!st.isOf(Blocks.WATER) && st.getFluidState().isEmpty()) {
                        if (st.getBlock() instanceof TrapdoorBlock) {
                           dropDepth++;
                        } else if (!st.getCollisionShape(world, p).isEmpty()) {
                           if (dy > 12 || plugCount >= 3 || !isBaseShaftPlugBlock(world, p, st)) {
                              safeLanding = dropDepth >= 6 && dropDepth <= 20;
                              break;
                           }

                           plugCount++;
                        } else {
                           dropDepth++;
                        }

                        dy++;
                        continue;
                     }

                     safeLanding = true;
                     break;
                  }

                  safeLanding = false;
                  break;
               }

               if (dropDepth >= 6 && safeLanding) {
                  double dSq = dx * dx + dz * dz;
                  if (dSq < bestDistSq) {
                     bestDistSq = dSq;
                     best = col.toImmutable();
                  }
               }
            }
         }
      }

      return best;
   }

   private static boolean isChestLikeBlock(Block block) {
      return block instanceof ChestBlock || block instanceof BarrelBlock || block instanceof ShulkerBoxBlock;
   }

   private static boolean isSameOrTwinChest(ClientWorld world, BlockPos a, BlockPos b) {
      if (a.equals(b)) {
         return true;
      } else if (a.getY() == b.getY() && a.getManhattanDistance(b) == 1) {
         Block ba = world.getBlockState(a).getBlock();
         Block bb = world.getBlockState(b).getBlock();
         return ba instanceof ChestBlock && bb instanceof ChestBlock;
      } else {
         return false;
      }
   }

   private static BlockPos findBestBaseChest(ClientWorld world, BlockPos origin, AutoMinerConfig config) {
      if (config.hasCustomStashChest) {
         BlockPos saved = new BlockPos(config.stashChestX, config.stashChestY, config.stashChestZ);
         if (saved.getSquaredDistance(origin) <= 576.0 && isChestLikeBlock(world.getBlockState(saved).getBlock())) {
            return saved;
         }
      }

      BlockPos best = null;
      double bestScore = -Double.MAX_VALUE;

      for (int dx = -14; dx <= 14; dx++) {
         for (int dy = -1; dy <= 3; dy++) {
            for (int dz = -14; dz <= 14; dz++) {
               BlockPos p = origin.add(dx, dy, dz);
               Block b = world.getBlockState(p).getBlock();
               if (isChestLikeBlock(b)) {
                  double score = -Math.sqrt(dx * dx + dz * dz) * 10.0;
                  Block below1 = world.getBlockState(p.down()).getBlock();
                  Block below2 = world.getBlockState(p.down(2)).getBlock();
                  boolean hasTrapdoorBelow = false;

                  for (Direction d : HORIZONTAL_DIRS) {
                     if (world.getBlockState(p.down().offset(d)).getBlock() instanceof TrapdoorBlock) {
                        hasTrapdoorBelow = true;
                        break;
                     }
                  }

                  if (below1 instanceof TrapdoorBlock) {
                     hasTrapdoorBelow = true;
                  }

                  if ((below1 instanceof HopperBlock || hasTrapdoorBelow) && below2 instanceof ChestBlock) {
                     score += 1000.0;
                  } else if (below1 instanceof HopperBlock) {
                     score += 450.0;
                  }

                  if (dy == 2) {
                     score += 120.0;
                  }

                  if (score > bestScore) {
                     bestScore = score;
                     best = p.toImmutable();
                  }
               }
            }
         }
      }

      return best;
   }

   private static boolean canSeeBaseChest(ClientWorld world, ClientPlayerEntity player, BlockPos chestPos) {
      HitResult ray = world.raycast(new RaycastContext(player.getEyePos(), Vec3d.ofCenter(chestPos), ShapeType.OUTLINE, FluidHandling.NONE, player));
      return ray instanceof BlockHitResult bhr && bhr.getType() == Type.BLOCK && isSameOrTwinChest(world, bhr.getBlockPos(), chestPos);
   }

   private static boolean isBaseWalkableAir(ClientWorld world, BlockPos pos) {
      BlockState st = world.getBlockState(pos);
      if (st.isAir() || st.isOf(Blocks.WATER)) {
         return true;
      } else if (st.getBlock() instanceof TrapdoorBlock) {
         return true;
      } else {
         VoxelShape shape = st.getCollisionShape(world, pos);
         return shape.isEmpty() || shape.getMax(Axis.Y) <= 0.45;
      }
   }

   private static boolean isBaseStandable(ClientWorld world, BlockPos feet) {
      if (isBaseWalkableAir(world, feet) && world.getBlockState(feet.up()).getCollisionShape(world, feet.up()).isEmpty()) {
         BlockState floor = world.getBlockState(feet.down());
         return floor.isOf(Blocks.LAVA) ? false : !floor.getCollisionShape(world, feet.down()).isEmpty() || world.getBlockState(feet).isOf(Blocks.WATER);
      } else {
         return false;
      }
   }

   private static List<BlockPos> findBaseWalkPath(ClientWorld world, BlockPos start, BlockPos chestPos) {
      ArrayDeque<BlockPos> queue = new ArrayDeque<>();
      Map<BlockPos, BlockPos> cameFrom = new HashMap<>();
      BlockPos startImm = start.toImmutable();
      queue.add(startImm);
      cameFrom.put(startImm, null);
      BlockPos bestGoal = null;
      double bestDistSq = Double.MAX_VALUE;
      int visited = 0;

      while (!queue.isEmpty() && visited < 420) {
         BlockPos cur = queue.poll();
         visited++;
         double hdx = cur.getX() - chestPos.getX();
         double hdz = cur.getZ() - chestPos.getZ();
         double horizDistSq = hdx * hdx + hdz * hdz;
         double dSq = cur.getSquaredDistance(chestPos);
         if (horizDistSq <= 4.0 && Math.abs(cur.getY() - chestPos.getY()) <= 3) {
            bestGoal = cur;
            break;
         }

         if (dSq < bestDistSq) {
            bestDistSq = dSq;
            bestGoal = cur;
         }

         for (Direction dir : HORIZONTAL_DIRS) {
            for (int dy = 0; dy <= 1; dy++) {
               BlockPos next = cur.offset(dir).up(dy);
               if (!cameFrom.containsKey(next)
                  && next.getManhattanDistance(startImm) <= 22
                  && isBaseStandable(world, next)
                  && (dy != 1 || world.getBlockState(cur.up(2)).getCollisionShape(world, cur.up(2)).isEmpty())) {
                  cameFrom.put(next.toImmutable(), cur);
                  queue.add(next.toImmutable());
               }
            }

            BlockPos down = cur.offset(dir).down();
            if (!cameFrom.containsKey(down) && down.getManhattanDistance(startImm) <= 22 && isBaseStandable(world, down)) {
               cameFrom.put(down.toImmutable(), cur);
               queue.add(down.toImmutable());
            }
         }
      }

      if (bestGoal != null && !bestGoal.equals(startImm)) {
         List<BlockPos> result = new ArrayList<>();

         for (BlockPos step = bestGoal; step != null && !step.equals(startImm); step = cameFrom.get(step)) {
            result.add(step);
         }

         Collections.reverse(result);
         return result;
      } else {
         return null;
      }
   }

   private static Slot findNextStashOreSlotForChest(ScreenHandler handler, ClientPlayerEntity player, AutoMinerConfig config, int topSize) {
      for (Slot slot : handler.slots) {
         if (slot.inventory == player.getInventory() && !stashTriedSlots.contains(slot.id)) {
            ItemStack stack = slot.getStack();
            if (isSelectedOreStashItem(stack, config) && canContainerAcceptItem(handler, topSize, stack)) {
               return slot;
            }
         }
      }

      return null;
   }

   private static boolean canContainerAcceptItem(ScreenHandler handler, int topSize, ItemStack stack) {
      int max = Math.min(topSize, handler.slots.size());

      for (int i = 0; i < max; i++) {
         ItemStack existing = handler.getSlot(i).getStack();
         if (existing.isEmpty()) {
            return true;
         }

         if (stack.isStackable() && ItemStack.areItemsAndComponentsEqual(existing, stack) && existing.getCount() < existing.getMaxCount()) {
            return true;
         }
      }

      return false;
   }

   private static int findSellConfirmSlot(ScreenHandler handler, int topSize) {
      int centerBottom = topSize - 5;
      if (centerBottom >= 0 && centerBottom < handler.slots.size() && handler.getSlot(centerBottom).hasStack() && !isFillerPane(handler.getSlot(centerBottom).getStack().getItem())) {
         return centerBottom;
      } else {
         int rowStart = Math.max(0, topSize - 9);

         for (int i = rowStart; i < Math.min(topSize, handler.slots.size()); i++) {
            ItemStack st = handler.getSlot(i).getStack();
            if (!st.isEmpty() && !isFillerPane(st.getItem())) {
               return i;
            }
         }

         return -1;
      }
   }

   private static boolean isFillerPane(Item item) {
      return item == Items.GRAY_STAINED_GLASS_PANE
         || item == Items.BLACK_STAINED_GLASS_PANE
         || item == Items.WHITE_STAINED_GLASS_PANE
         || item == Items.LIGHT_GRAY_STAINED_GLASS_PANE;
   }

   private static void scanNearbyOres(ClientWorld world, ClientPlayerEntity player, AutoMinerConfig config, int curNonJunkCount) {
      BlockPos playerPos = player.getBlockPos();
      for (BlockPos pos : List.copyOf(veinQueue)) {
         BlockState st = world.getBlockState(pos);
         if (!config.isTargetOreBlock(st.getBlock()) || isTempBlocked(pos) || !isSafeToBreak(world, pos, config)) {
            if (isPassable(world, pos, st) && !recentMinedOres.containsKey(pos) && pos.getSquaredDistance(playerPos) <= 36.0) {
               recordBrokenOreForDrops(player, pos, miningOreType, config, curNonJunkCount);
            }

            veinQueue.remove(pos);
         }
      }

      BlockPos center = player.getBlockPos();
      int r = Pickaxe.range(config);
      int high = Math.min(r, 7);
      List<BlockPos> newlyFound = null;
      // Duży obszar przegląda się po każdym kroku, a w miejscu co kilka ticków.
      boolean look = !center.equals(lastScan) || (tickCounter & 3L) == 0L;
      lastScan = center.toImmutable();

      for (int dy = look ? -high : 1; dy <= (look ? high : 0); dy++) {
         for (int dx = -r; dx <= r; dx++) {
            for (int dz = -r; dz <= r; dz++) {
               BlockPos pos = center.add(dx, dy, dz);
               if (!veinQueue.contains(pos) && !isTempBlocked(pos)) {
                  BlockState st = world.getBlockState(pos);
                  if (config.isTargetOreBlock(st.getBlock()) && !isBeyondBorder(pos) && isSafeToBreak(world, pos, config)) {
                     if (newlyFound == null) {
                        newlyFound = new ArrayList<>();
                     }

                     newlyFound.add(pos.toImmutable());
                  }
               }
            }
         }
      }

      if (newlyFound != null) {
         for (BlockPos seed : newlyFound) {
            if (!veinQueue.contains(seed)) {
               floodFillVein(world, seed, config);
            }
         }
      }

      if ((tickCounter & 3L) == 0L) {
         recallOres(world, playerPos, config);
      }

      if (!antiXrayWatch.isEmpty()) {
         for (BlockPos watched : antiXrayWatch.keySet()) {
            scanNeighborsAfterBreak(world, watched, config);
         }
      }
   }

   private static void floodFillVein(ClientWorld world, BlockPos seed, AutoMinerConfig config) {
      ArrayDeque<BlockPos> queue = new ArrayDeque<>();
      queue.add(seed);
      veinQueue.add(seed);
      int added = 1;

      while (!queue.isEmpty() && added < 64 && veinQueue.size() < 96) {
         BlockPos cur = queue.poll();

         for (int dx = -1; dx <= 1; dx++) {
            for (int dy = -1; dy <= 1; dy++) {
               for (int dz = -1; dz <= 1; dz++) {
                  if (dx != 0 || dy != 0 || dz != 0) {
                     BlockPos next = cur.add(dx, dy, dz);
                     if (!veinQueue.contains(next) && !isTempBlocked(next)) {
                        BlockState st = world.getBlockState(next);
                        if (config.isTargetOreBlock(st.getBlock()) && isSafeToBreak(world, next, config)) {
                           veinQueue.add(next.toImmutable());
                           queue.add(next.toImmutable());
                           added++;
                        }
                     }
                  }
               }
            }
         }
      }
   }

   private static boolean tickOreMining(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config) {
      Vec3d eye = player.getEyePos();
      if (activeOreTarget == null
         || !veinQueue.contains(activeOreTarget)
         || isTempBlocked(activeOreTarget)
         || !config.isTargetOreBlock(world.getBlockState(activeOreTarget).getBlock())
         || !isSafeToBreak(world, activeOreTarget, config)) {
         activeOreTarget = pickBestOreTarget(world, player, eye, null);
         nextOreCheckTick = tickCounter + 16L;
      } else if (tickCounter >= nextOreCheckTick) {
         // Po drodze mogła się odsłonić bliższa ruda.
         nextOreCheckTick = tickCounter + 16L;
         BlockPos closer = pickBestOreTarget(world, player, eye, activeOreTarget);
         if (closer != null && !closer.equals(activeOreTarget)) {
            activeOreTarget = closer;
            path.clear();
         }
      }

      BlockPos targetOre = activeOreTarget;
      if (targetOre == null) {
         return false;
      } else {
         Block oreBlock = world.getBlockState(targetOre).getBlock();
         state = State.MINING_ORE;
         detail = orePlan(world, config, oreBlock);
         Vec3d oreCenter = Vec3d.ofCenter(targetOre);
         BlockPos feet = player.getBlockPos();
         boolean standingOnOre = targetOre.equals(feet.down());
         double horizSq = Math.pow(oreCenter.x - player.getX(), 2.0) + Math.pow(oreCenter.z - player.getZ(), 2.0);
         boolean verticalClose = targetOre.getY() >= feet.getY() - 1 && targetOre.getY() <= feet.getY() + 2;
         boolean closeEnough = horizSq <= NEAR_SQ && verticalClose;
         boolean reach = !standingOnOre && isOreInReach(world, player, eye, targetOre);
         if (reach) {
            if (horizSq > NEAR_SQ && comeCloser(client, player, world, targetOre, config)) {
               updateWalkStuckDetector(client, player, world, config);
               return true;
            }

            VisibleAim open = findVisibleAimPoint(world, player, eye, targetOre);
            if (horizSq <= NEAR_SQ || path.isEmpty()) {
               releaseMovementKeys(client);
            }

            mineBlock(client, player, world, targetOre, open.aimPoint, config, true, null, 0);
            return true;
         }

         if (eye.squaredDistanceTo(oreCenter) <= 25.0 && !client.options.attackKey.isPressed() && oreIdleTicks.merge(targetOre, 1, Integer::sum) > ORE_IDLE_LIMIT) {
            // Kręci się tuż obok i nic nie kopie, więc ruda jest poza zasięgiem, np. pod wodą. Idzie dalej.
            oreIdleTicks.remove(targetOre);
            oreFails.merge(targetOre, 3, Integer::sum);
            postponeOre(targetOre);
            activeOreTarget = null;
            path.clear();
            return !veinQueue.isEmpty();
         }

         if (!closeEnough && !standingOnOre) {
            if (path.isEmpty() || !isPathValidForTarget(world, feet, path, targetOre, config)) {
               List<BlockPos> closePath = findSafePathToOre(world, feet, targetOre, config, true);
               if (closePath != null && !closePath.isEmpty()) {
                  path.clear();
                  path.addAll(closePath);
                  oreArrival = path.peekLast();
                  oreArrivalFor = targetOre;
                  walkStepTicks = 0;
                  lastWalkStep = null;
               }
            }

            if (!path.isEmpty()) {
               followPathStep(client, player, world, config);
               updateWalkStuckDetector(client, player, world, config);
               return true;
            }
         }

         if (!standingOnOre && eye.squaredDistanceTo(oreCenter) <= 18.0625 && isSafeToBreak(world, targetOre, config)) {
            VisibleAim visible = findVisibleAimPoint(world, player, eye, targetOre);
            if (visible != null) {
               path.clear();
               releaseMovementKeys(client);
               mineBlock(client, player, world, targetOre, visible.aimPoint, config, true, null, 0);
               return true;
            }

            BlockPos blocker = findFirstBlocker(world, player, eye, oreCenter, targetOre);
            if (blocker != null
               && !blocker.equals(feet.down())
               && isSafeToBreak(world, blocker, config)
               && eye.squaredDistanceTo(Vec3d.ofCenter(blocker)) <= 18.0625) {
               path.clear();
               releaseMovementKeys(client);
               VisibleAim bVis = findVisibleAimPoint(world, player, eye, blocker);
               Vec3d bAim = bVis != null ? bVis.aimPoint : Vec3d.ofCenter(blocker);
               mineBlock(client, player, world, blocker, bAim, config, false, null, 0);
               return true;
            }
         }

         if (feet.equals(oreArrival) && targetOre.equals(oreArrivalFor)) {
            // Doszedł najbliżej, jak się da, a ruda dalej jest zasłonięta, np. wodą. Chodzenie w kółko nic nie da.
            oreArrival = null;
            postponeOre(targetOre);
            activeOreTarget = null;
            path.clear();
            return !veinQueue.isEmpty();
         }

         if (path.isEmpty() || !isPathValidForTarget(world, feet, path, targetOre, config)) {
            List<BlockPos> found = findSafePathToOre(world, feet, targetOre, config, false);
            if (found == null || found.isEmpty()) {
               postponeOre(targetOre);
               activeOreTarget = null;
               path.clear();
               return !veinQueue.isEmpty();
            }

            path.clear();
            path.addAll(found);
            oreArrival = path.peekLast();
            oreArrivalFor = targetOre;
            walkStepTicks = 0;
            lastWalkStep = null;
         }

         followPathStep(client, player, world, config);
         updateWalkStuckDetector(client, player, world, config);
         return true;
      }
   }

   /**
    * Podchodzi do bloku, zamiast kopać go z daleka, bo i tak trzeba potem pójść po to, co wypadnie.
    * false: jest już blisko albo nie ma krótkiej drogi, więc można kopać stąd. Gdy droga jest wolna,
    * idzie i pozwala kopać po drodze.
    */
   private static boolean comeCloser(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, BlockPos target, AutoMinerConfig config) {
      BlockPos feet = player.getBlockPos();
      if (target.equals(noWayTo) && tickCounter < noWayUntil) {
         path.clear();
         return false;
      }

      if (path.isEmpty() || flatDistanceSq(path.peekLast(), target) > 3.1 || !isPathValidForTarget(world, feet, path, target, config)) {
         List<BlockPos> closer = findSafePathToOre(world, feet, target, config, true);
         int dig = 0;
         if (closer != null) {
            BlockPos prev = feet;
            for (BlockPos step : closer) {
               dig += step.equals(prev) ? 0 : countBlocksToBreakForStep(world, prev, step);
               prev = step;
            }
         }

         path.clear();
         if (closer == null || closer.isEmpty() || closer.size() > 8 || dig > 6) {
            noWayTo = target.toImmutable();
            noWayUntil = tickCounter + 20L;
            return false;
         }

         path.addAll(closer);
         walkStepTicks = 0;
         lastWalkStep = null;
      }

      BlockPos step = path.peekFirst();
      if (step.equals(feet) && path.size() > 1) {
         path.pollFirst();
         step = path.peekFirst();
      }

      if (step.getY() == feet.getY()
         && player.isOnGround()
         && canStepBetween(world, feet, step, config)
         && countBlocksToBreakForStep(world, feet, step) == 0
         && !isPileFalling(world, step)) {
         steerTo(client, player, step.getX() + 0.5, step.getZ() + 0.5, path.size() == 1);
         return false;
      }

      followPathStep(client, player, world, config);
      return true;
   }

   private static double flatDistanceSq(BlockPos a, BlockPos b) {
      double dx = a.getX() - b.getX();
      double dz = a.getZ() - b.getZ();
      return dx * dx + dz * dz;
   }

   private static boolean hasNearbyValuableDrop(ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config, BlockPos focusPos) {
      Box searchBox = player.getBoundingBox().expand(7.5, 5.0, 7.5);
      if (focusPos != null) {
         searchBox = searchBox.union(new Box(focusPos).expand(5.0, 4.0, 5.0));
      }

      for (ItemEntity item : world.getEntitiesByClass(
         ItemEntity.class, searchBox, e -> !e.isRemoved() && !e.getStack().isEmpty() && !isDropIgnored(e.getId()) && isValuableOreDrop(e, config)
      )) {
         if (canInventoryAcceptItem(player, item.getStack())) {
            BlockPos itemPos = item.getBlockPos();
            if (!isDangerousBlock(world.getBlockState(itemPos)) && world.getBlockState(itemPos.down()).getFluidState().isEmpty()) {
               return true;
            }
         }
      }

      return false;
   }

   private static int countNonJunkInventoryItems(ClientPlayerEntity player, AutoMinerConfig config) {
      int total = 0;

      for (int i = 0; i < 36; i++) {
         ItemStack stack = player.getInventory().getStack(i);
         if (!stack.isEmpty() && !isSellableItem(stack, config)) {
            total += stack.getCount();
         }
      }

      return total;
   }

   private static boolean hasAnyRoomForDrops(ClientPlayerEntity player, AutoMinerConfig config) {
      for (int i = 0; i < 36; i++) {
         ItemStack slot = player.getInventory().getStack(i);
         if (slot.isEmpty()) {
            return true;
         }

         if (slot.isStackable() && slot.getCount() < slot.getMaxCount() && !isSellableItem(slot, config)) {
            return true;
         }
      }

      return false;
   }

   private static boolean hasOreInReach(World world, ClientPlayerEntity player) {
      Vec3d eye = player.getEyePos();
      for (BlockPos ore : veinQueue) {
         if (isOreInReach(world, player, eye, ore)) {
            return true;
         }
      }

      return false;
   }

   /** Zapamiętuje, że przy nogach leży coś do podniesienia, bo za chwilę samo wpadnie do plecaka. */
   private static void noteDropNear(ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config) {
      if (!world.getEntitiesByClass(ItemEntity.class, player.getBoundingBox().expand(2.0), e -> !e.isRemoved() && isValuableOreDrop(e, config)).isEmpty()) {
         dropNearTick = tickCounter;
      }
   }

   private static boolean hasFreshDrop(ClientWorld world, AutoMinerConfig config, BlockPos pos) {
      return pos != null
         && !world.getEntitiesByClass(
               ItemEntity.class, new Box(pos).expand(1.5, 3.0, 1.5), e -> !e.isRemoved() && e.getItemAge() < 40 && isValuableOreDrop(e, config)
            )
            .isEmpty();
   }

   /**
    * Czy najpierw podnieść to, co leży, zamiast iść po następną rudę. Rudę w zasięgu ręki bot kopie od razu,
    * bo świeżego przedmiotu i tak nie da się podnieść przez pół sekundy. Zanim odejdzie, zbiera wszystko.
    */
   private static boolean shouldCollectBeforeOre(ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config) {
      if (!config.collectOreDrops) {
         return false;
      }

      ItemEntity nearest = null;
      double nearestSq = Double.MAX_VALUE;
      boolean waiting = false;
      for (ItemEntity e : world.getEntitiesByClass(
         ItemEntity.class, player.getBoundingBox().expand(10.0, 8.0, 10.0), ex -> !ex.isRemoved() && !isDropIgnored(ex.getId()) && isValuableOreDrop(ex, config)
      )) {
         if (canInventoryAcceptItem(player, e.getStack())) {
            if (e.getId() == activeDropEntityId) {
               return true;
            }

            double distSq = player.squaredDistanceTo(e);
            waiting |= e.getItemAge() >= 100 || distSq > 25.0;
            if (distSq < nearestSq) {
               nearestSq = distSq;
               nearest = e;
            }
         }
      }

      if (nearest == null) {
         return false;
      }

      if (nearest.getItemAge() >= 10 && nearestSq <= 4.0) {
         // Ruda, na którą już patrzy, pęknie za chwilę. Inaczej odwracałby się od niej i zaraz do niej wracał.
         return !isFinishingOre(world, player);
      }

      // Kilka rud obok siebie zbiera naraz, ale nic nie może leżeć długo ani zostać daleko z tyłu. Gdy leży bliżej
      // niż następna ruda, podnosi od razu: inaczej odszedłby kawałek i zaraz zawracał.
      return !hasOreInReach(world, player)
         && (waiting || !isOreNear(nearest.getBlockPos(), 5.5) || Math.sqrt(nearestSq) + 0.5 < nextOreDistance(player));
   }

   private static boolean isFinishingOre(World world, ClientPlayerEntity player) {
      return miningPos != null
         && miningWasOre
         && veinQueue.contains(miningPos)
         && (miningHitTicks > 0 || aimError(player) < 20.0F)
         && isOreInReach(world, player, player.getEyePos(), miningPos);
   }

   private static double nextOreDistance(ClientPlayerEntity player) {
      double best = Double.MAX_VALUE;
      for (BlockPos ore : veinQueue) {
         if (!isTempBlocked(ore)) {
            best = Math.min(best, Math.sqrt(player.squaredDistanceTo(Vec3d.ofCenter(ore))));
         }
      }

      return best;
   }

   private static boolean isOreNear(BlockPos from, double range) {
      for (BlockPos ore : veinQueue) {
         if (!isTempBlocked(ore) && ore.getSquaredDistance(from) <= range * range) {
            return true;
         }
      }

      return false;
   }

   /** Nieudane podejście: krótka przerwa i jeszcze dwie próby z innego miejsca, dopiero potem rezygnacja. */
   private static void giveUpDrop(ItemEntity drop) {
      int fails = dropFailCount.merge(drop.getId(), 1, Integer::sum);
      ignoredDropIds.put(drop.getId(), tickCounter + (fails < 3 ? 20L : 6000L));
   }

   private static boolean canInventoryAcceptItem(ClientPlayerEntity player, ItemStack incoming) {
      if (incoming != null && !incoming.isEmpty()) {
         boolean incomingStackable = incoming.isStackable();
         int incomingMax = incoming.getMaxCount();

         for (int i = 0; i < 36; i++) {
            ItemStack slot = player.getInventory().getStack(i);
            if (slot.isEmpty()) {
               return true;
            }

            if (incomingStackable && slot.isStackable()) {
               int maxStack = Math.min(slot.getMaxCount(), incomingMax);
               if (slot.getCount() < maxStack && ItemStack.areItemsAndComponentsEqual(slot, incoming)) {
                  return true;
               }
            }
         }

         return false;
      } else {
         return false;
      }
   }

   private static boolean isMuchCloser(ClientPlayerEntity player, ItemEntity near, ItemEntity far) {
      double nearDist = Math.sqrt(player.squaredDistanceTo(near));
      return nearDist <= 2.5 && Math.abs(near.getY() - player.getY()) <= 2.0 && Math.sqrt(player.squaredDistanceTo(far)) > nearDist + 2.0;
   }

   private static boolean handleCollectDrops(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config, double maxHorizRange) {
      if (!config.collectOreDrops) {
         resetActiveDropState();
         return false;
      } else {
         boolean fullScan = maxHorizRange >= 9.5;
         double scanHoriz = fullScan ? 10.0 : Math.max(maxHorizRange, 6.5);
         double scanVert = fullScan ? 8.0 : 4.0;
         Box searchBox = player.getBoundingBox().expand(scanHoriz, scanVert, scanHoriz);
         Map<Integer, ItemEntity> uniqueItems = new HashMap<>();

         for (ItemEntity e : world.getEntitiesByClass(
            ItemEntity.class, searchBox, ex -> !ex.isRemoved() && !ex.getStack().isEmpty() && isValuableOreDrop(ex, config)
         )) {
            uniqueItems.put(e.getId(), e);
         }

         if (fullScan && !pendingDropZones.isEmpty()) {
            BlockPos playerBlock = player.getBlockPos();
            Iterator<Entry<BlockPos, Long>> zit = pendingDropZones.entrySet().iterator();

            while (zit.hasNext()) {
               Entry<BlockPos, Long> entry = zit.next();
               BlockPos zone = entry.getKey();
               if (entry.getValue() <= tickCounter) {
                  zit.remove();
                  pendingDropZoneBornTick.remove(zone);
               } else {
                  double distSqToZone = zone.getSquaredDistance(playerBlock);
                  if (!(distSqToZone > 324.0)) {
                     Box zoneBox = new Box(zone).expand(5.0, 4.0, 5.0);
                     List<ItemEntity> zoneItems = world.getEntitiesByClass(
                        ItemEntity.class, zoneBox, ex -> !ex.isRemoved() && !ex.getStack().isEmpty() && isValuableOreDrop(ex, config)
                     );

                     for (ItemEntity e : zoneItems) {
                        uniqueItems.put(e.getId(), e);
                     }

                     long born = pendingDropZoneBornTick.getOrDefault(zone, 0L);
                     if (zoneItems.isEmpty() && distSqToZone <= 6.25 && tickCounter - born >= 12L) {
                        zit.remove();
                        pendingDropZoneBornTick.remove(zone);
                     }
                  }
               }
            }
         }

         List<ItemEntity> candidates = new ArrayList<>();
         ItemEntity lockedActive = null;

         for (ItemEntity item : uniqueItems.values()) {
            if (!isDropIgnored(item.getId()) && canInventoryAcceptItem(player, item.getStack())) {
               BlockPos itemPos = item.getBlockPos();
               if (!isDangerousBlock(world.getBlockState(itemPos))
                  && world.getBlockState(itemPos.down()).getFluidState().isEmpty()
                  && !Barrier.isBeyond(itemPos, WALL_BESIDE)) {
                  boolean isLocked = item.getId() == activeDropEntityId;
                  if (!fullScan) {
                     double dx = item.getX() - player.getX();
                     double dz = item.getZ() - player.getZ();
                     double dy = Math.abs(item.getY() - player.getY());
                     double allowedHoriz = isLocked ? 6.5 : maxHorizRange;
                     double allowedVert = isLocked ? 4.0 : 3.0;
                     if (dx * dx + dz * dz > allowedHoriz * allowedHoriz || dy > allowedVert) {
                        continue;
                     }
                  }

                  if (isLocked) {
                     lockedActive = item;
                  } else {
                     candidates.add(item);
                  }
               }
            }
         }

         candidates.sort(Comparator.comparingDouble(player::squaredDistanceTo));
         if (lockedActive != null) {
            // Świeżo wykopana rzecz leży tuż obok, a wybrana daleko: najpierw bliska, żeby po nią nie wracać.
            boolean closerFirst = !candidates.isEmpty() && isMuchCloser(player, candidates.get(0), lockedActive);
            candidates.add(closerFirst ? 1 : 0, lockedActive);
         }

         if (candidates.isEmpty()) {
            resetActiveDropState();
            return false;
         } else {
            BlockPos feet = player.getBlockPos();
            int tried = 0;

            for (ItemEntity nearestDrop : candidates) {
               if (tried < 4) {
                  tried++;
                  if (nearestDrop.getId() != activeDropEntityId) {
                     activeDropEntityId = nearestDrop.getId();
                     dropPickupTicks = 0;
                     dropLeanTicks = 0;
                     dropPathFailTicks = 0;
                     dropPathIsFallback = false;
                     path.clear();
                  }

                  boolean activelyMining = client.interactionManager != null && client.interactionManager.isBreakingBlock();
                  if (!activelyMining || (tickCounter & 1L) == 0L) {
                     dropPickupTicks++;
                  }

                  if (dropPickupTicks > 180) {
                     giveUpDrop(nearestDrop);
                     resetActiveDropState();
                     path.clear();
                     continue;
                  } else {
                     state = State.COLLECTING;
                     detail = nearestDrop.getStack().getName().getString();
                     BlockPos dropBlock = nearestDrop.getBlockPos();
                     double dxDrop = nearestDrop.getX() - player.getX();
                     double dzDrop = nearestDrop.getZ() - player.getZ();
                     double horizSq = dxDrop * dxDrop + dzDrop * dzDrop;
                     double dyDrop = nearestDrop.getY() - player.getY();
                     if (!nearestDrop.isOnGround() && nearestDrop.getVelocity().y < -0.04 && dyDrop > 0.45 && horizSq <= 5.76) {
                        dropPathFailTicks = 0;
                        cancelMining(client);
                        releaseMovementKeys(client);
                        aimActive = false;
                        workAhead(client, player, world, config, feet, dropBlock);
                        return true;
                     }

                     if (dyDrop > 1.45) {
                        BlockPos support = findDropSupportBlock(world, nearestDrop, feet, config);
                        if (support != null) {
                           Vec3d eye = player.getEyePos();
                           Vec3d supCenter = Vec3d.ofCenter(support);
                           double supSq = Math.pow(supCenter.x - player.getX(), 2.0) + Math.pow(supCenter.z - player.getZ(), 2.0);
                           if (supSq > NEAR_SQ && comeCloser(client, player, world, support, config)) {
                              dropPathFailTicks = 0;
                              detail = "zrzucam " + nearestDrop.getStack().getName().getString();
                              return true;
                           }

                           if (eye.squaredDistanceTo(supCenter) <= 18.0625) {
                              VisibleAim vis = findVisibleAimPoint(world, player, eye, support);
                              if (vis != null) {
                                 dropPathFailTicks = 0;
                                 if (supSq <= NEAR_SQ || path.isEmpty()) {
                                    path.clear();
                                    releaseMovementKeys(client);
                                 }

                                 detail = "zrzucam " + nearestDrop.getStack().getName().getString();
                                 mineBlock(client, player, world, support, vis.aimPoint, config, false, null, 0);
                                 return true;
                              }

                              BlockPos blocker = findFirstBlocker(world, player, eye, supCenter, support);
                              if (blocker != null
                                 && blocker.getY() >= feet.getY()
                                 && !blocker.equals(feet.down())
                                 && isSafeToBreak(world, blocker, config)
                                 && eye.squaredDistanceTo(Vec3d.ofCenter(blocker)) <= 18.0625) {
                                 dropPathFailTicks = 0;
                                 path.clear();
                                 releaseMovementKeys(client);
                                 detail = "zrzucam " + nearestDrop.getStack().getName().getString();
                                 VisibleAim bVis = findVisibleAimPoint(world, player, eye, blocker);
                                 mineBlock(client, player, world, blocker, bVis != null ? bVis.aimPoint : Vec3d.ofCenter(blocker), config, false, null, 0);
                                 return true;
                              }
                           }

                           if (path.isEmpty() || !isPathValidForTarget(world, feet, path, support, config)) {
                              List<BlockPos> supPath = findSafePathToOre(world, feet, support, config, true);
                              if (supPath == null || supPath.isEmpty()) {
                                 supPath = findSafePathToOre(world, feet, support, config, false);
                              }

                              if (supPath != null && !supPath.isEmpty()) {
                                 path.clear();
                                 path.addAll(supPath);
                                 walkStepTicks = 0;
                                 lastWalkStep = null;
                              }
                           }

                           if (!path.isEmpty()) {
                              dropPathFailTicks = 0;
                              detail = "zrzucam " + nearestDrop.getStack().getName().getString();
                              followPathStep(client, player, world, config);
                              return true;
                           }
                        }
                     }

                     boolean sameCol = dropBlock.getX() == feet.getX() && dropBlock.getZ() == feet.getZ();
                     int dropColManhattan = Math.abs(dropBlock.getX() - feet.getX()) + Math.abs(dropBlock.getZ() - feet.getZ());
                     boolean verticalPickupReach = dyDrop >= -0.3 && dyDrop <= 1.45;
                     BlockPos dropSameY = new BlockPos(dropBlock.getX(), feet.getY(), dropBlock.getZ());
                     boolean directColClear = sameCol
                        || dropColManhattan <= 1
                           && isSafeStandPos(world, dropSameY, config)
                           && isPassable(world, dropSameY, world.getBlockState(dropSameY))
                           && isPassable(world, dropSameY.up(), world.getBlockState(dropSameY.up()));
                     if (dropPickupTicks < 22 && horizSq <= 3.4225000000000003 && verticalPickupReach && directColClear) {
                        dropPathFailTicks = 0;
                        cancelMining(client);
                        path.clear();
                        if (horizSq > 1.7) {
                           Vec3d lookPt = new Vec3d(
                              nearestDrop.getX(), MathHelper.clamp(nearestDrop.getY() + 0.2, player.getY() + 0.4, player.getEyeY()), nearestDrop.getZ()
                           );
                           aimToward(player, lookPt, 12.0F, 320.0F);
                        } else {
                           aimActive = false;
                        }

                        steerTo(client, player, nearestDrop.getX(), nearestDrop.getZ(), true);
                        workAhead(client, player, world, config, isSafeStandPos(world, dropSameY, config) ? dropSameY : feet, dropBlock);
                        return true;
                     }

                     boolean feetFloorSafe = isSafeFloor(world, feet.down(), config);
                     double leanX = MathHelper.clamp(nearestDrop.getX(), feet.getX() + 0.2, feet.getX() + 0.8);
                     double leanZ = MathHelper.clamp(nearestDrop.getZ(), feet.getZ() + 0.2, feet.getZ() + 0.8);
                     boolean inLeanReach = Math.abs(nearestDrop.getX() - leanX) <= 1.15
                        && Math.abs(nearestDrop.getZ() - leanZ) <= 1.15
                        && dyDrop >= -0.3
                        && dyDrop <= 1.45;
                     if (feetFloorSafe && inLeanReach && dropLeanTicks < 14) {
                        dropPathFailTicks = 0;
                        dropLeanTicks++;
                        performSafeEdgeLeanPickup(client, player, feet, nearestDrop, dyDrop);
                        workAhead(client, player, world, config, feet, dropBlock);
                        return true;
                     }

                     boolean requireExact = dropLeanTicks >= 14 || dropPickupTicks >= 22;
                     boolean pathValid = !path.isEmpty()
                        && isPathNearDrop(path.peekLast(), nearestDrop, requireExact && !dropPathIsFallback)
                        && isPathStillSafe(world, feet, path, config);
                     if (!pathValid) {
                        dropPathIsFallback = false;
                        List<BlockPos> dropPath = findSafePathToDrop(world, feet, nearestDrop, config, requireExact);
                        if (dropPath == null && requireExact && !isPathNearDrop(feet, nearestDrop, false)) {
                           dropPath = findSafePathToDrop(world, feet, nearestDrop, config, false);
                           if (dropPath != null && !dropPath.isEmpty()) {
                              dropPathIsFallback = true;
                           }
                        }

                        if (dropPath == null || dropPath.isEmpty()) {
                           if ((!nearestDrop.isOnGround() || !player.isOnGround()) && dropPickupTicks < 40) {
                              cancelMining(client);
                              releaseMovementKeys(client);
                              aimActive = false;
                              return true;
                           }

                           if (feetFloorSafe && inLeanReach && dropLeanTicks < 28) {
                              dropLeanTicks++;
                              performSafeEdgeLeanPickup(client, player, feet, nearestDrop, dyDrop);
                              return true;
                           }

                           dropPathFailTicks++;
                           if (dropPathFailTicks < 4) {
                              cancelMining(client);
                              releaseMovementKeys(client);
                              aimActive = false;
                              return true;
                           }

                           giveUpDrop(nearestDrop);
                           resetActiveDropState();
                           path.clear();
                           continue;
                        }

                        dropPathFailTicks = 0;
                        path.clear();
                        path.addAll(dropPath);
                        walkStepTicks = 0;
                        lastWalkStep = null;
                     }

                     dropPathFailTicks = 0;
                     followPathStep(client, player, world, config);
                     return true;
                  }
               }
               break;
            }

            resetActiveDropState();
            return false;
         }
      }
   }

   private static void resetActiveDropState() {
      activeDropEntityId = -1;
      dropPickupTicks = 0;
      dropLeanTicks = 0;
      dropPathFailTicks = 0;
      dropPathIsFallback = false;
   }

   private static BlockPos findDropSupportBlock(World world, ItemEntity drop, BlockPos feet, AutoMinerConfig config) {
      double x = drop.getX();
      double y = drop.getY();
      double z = drop.getZ();
      double[] yOffsets = new double[]{0.12, 0.65};
      double[][] xzOffsets = new double[][]{
         {0.0, 0.0}, {0.14, 0.0}, {-0.14, 0.0}, {0.0, 0.14}, {0.0, -0.14}, {0.14, 0.14}, {-0.14, -0.14}, {0.14, -0.14}, {-0.14, 0.14}
      };

      for (double yo : yOffsets) {
         for (double[] xzo : xzOffsets) {
            BlockPos cand = BlockPos.ofFloored(x + xzo[0], y - yo, z + xzo[1]);
            if (cand.getY() > feet.getY() && !cand.equals(feet.down())) {
               BlockState st = world.getBlockState(cand);
               if (!isPassable(world, cand, st) && isSafeToBreak(world, cand, config)) {
                  return cand.toImmutable();
               }
            }
         }
      }

      return null;
   }

   /**
    * Świeżego przedmiotu nie da się podnieść przez pół sekundy. Kilofem, od którego bloki pękają od razu, bot
    * kopie w tym czasie początek dalszej drogi.
    */
   private static void workAhead(
      MinecraftClient client, ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config, BlockPos cell, BlockPos drop
   ) {
      if (Pickaxe.level() < 10) {
         return;
      }

      if (!cell.equals(aheadFrom) || tickCounter >= aheadUntil) {
         aheadFrom = cell.toImmutable();
         aheadUntil = tickCounter + 12L;
         aheadSteps.clear();
         BlockPos ore = null;
         double best = Double.MAX_VALUE;
         for (BlockPos pos : veinQueue) {
            double score = Math.sqrt(pos.getSquaredDistance(cell)) + orePlanBias(cell, pos);
            if (score < best && !isTempBlocked(pos)) {
               best = score;
               ore = pos;
            }
         }

         if (ore != null) {
            List<BlockPos> steps = findSafePathToOre(world, cell, ore, config, true);
            if (steps != null) {
               aheadSteps.addAll(steps);
            }
         } else if (cell.getY() == baseY) {
            aheadSteps.add(cell.offset(tunnelDir));
            aheadSteps.add(cell.offset(tunnelDir, 2));
         }
      }

      Vec3d eye = player.getEyePos();
      BlockPos prev = cell;
      int i = 0;
      for (BlockPos step : aheadSteps) {
         if (step.equals(prev)) {
            continue;
         }

         if (++i > 3 || !canStepBetween(world, prev, step, config)) {
            return;
         }

         BlockPos block = findNextStepBlockToClear(world, prev, step);
         if (block != null) {
            if (block.equals(drop.down()) || !isSafeToBreak(world, block, config) || collapseTicks(world, block) > 0) {
               return;
            }

            if (Math.abs(MathHelper.wrapDegrees(yawTo(player, block.getX() + 0.5, block.getZ() + 0.5) - player.getYaw())) > 80.0F) {
               return;
            }

            VisibleAim vis = findVisibleAimPoint(world, player, eye, block);
            if (vis != null && Pickaxe.isInstant(world, block) && eye.squaredDistanceTo(vis.aimPoint) <= 18.0) {
               mineBlock(client, player, world, block, vis.aimPoint, config, config.isTargetOreBlock(world.getBlockState(block).getBlock()), null, 0);
            } else {
               aimToward(player, nearestPointTo(player, eye, new Box(block)), 19.0F, 420.0F);
            }

            return;
         }

         prev = step;
      }
   }

   private static void performSafeEdgeLeanPickup(MinecraftClient client, ClientPlayerEntity player, BlockPos feet, ItemEntity drop, double dyDrop) {
      cancelMining(client);
      path.clear();
      dropWallLeanActive = true;
      double targetX = MathHelper.clamp(drop.getX(), feet.getX() + 0.22, feet.getX() + 0.78);
      double targetZ = MathHelper.clamp(drop.getZ(), feet.getZ() + 0.22, feet.getZ() + 0.78);
      aimActive = false;
      steerTo(client, player, targetX, targetZ, true);
   }

   private static boolean isValuableOreDrop(ItemEntity entity, AutoMinerConfig config) {
      ItemStack stack = entity.getStack();
      if (stack.isEmpty()) {
         return false;
      } else {
         Item item = stack.getItem();
         if (item instanceof BlockItem bi && config.isTargetOreBlock(bi.getBlock())) {
            return true;
         } else if (SELLABLE_JUNK.contains(item)) {
            return false;
         } else {
            OreType dropOre = oreTypeForDropItem(item);
            if (dropOre != null) {
               if (config.isOreSelected(dropOre)) {
                  return true;
               } else {
                  if (!config.customBlocks.isEmpty()) {
                     for (BlockPos mined : recentMinedOres.keySet()) {
                        if (Vec3d.ofCenter(mined).squaredDistanceTo(entity.getX(), entity.getY(), entity.getZ()) <= 6.25) {
                           return true;
                        }
                     }
                  }

                  return false;
               }
            } else {
               for (BlockPos minedx : recentMinedOres.keySet()) {
                  if (Vec3d.ofCenter(minedx).squaredDistanceTo(entity.getX(), entity.getY(), entity.getZ()) <= 20.25) {
                     return true;
                  }
               }

               return false;
            }
         }
      }
   }

   private static OreType oreTypeForDropItem(Item item) {
      if (item == Items.DIAMOND || item == Items.DIAMOND_BLOCK || item == Items.DIAMOND_ORE || item == Items.DEEPSLATE_DIAMOND_ORE) {
         return OreType.DIAMOND;
      } else if (item == Items.ANCIENT_DEBRIS || item == Items.NETHERITE_SCRAP || item == Items.NETHERITE_INGOT) {
         return OreType.ANCIENT_DEBRIS;
      } else if (item == Items.EMERALD || item == Items.EMERALD_BLOCK || item == Items.EMERALD_ORE || item == Items.DEEPSLATE_EMERALD_ORE) {
         return OreType.EMERALD;
      } else if (item == Items.RAW_GOLD
         || item == Items.RAW_GOLD_BLOCK
         || item == Items.GOLD_BLOCK
         || item == Items.GOLD_NUGGET
         || item == Items.GOLD_INGOT
         || item == Items.GOLD_ORE
         || item == Items.DEEPSLATE_GOLD_ORE
         || item == Items.NETHER_GOLD_ORE) {
         return OreType.GOLD;
      } else if (item == Items.RAW_IRON
         || item == Items.RAW_IRON_BLOCK
         || item == Items.IRON_BLOCK
         || item == Items.IRON_NUGGET
         || item == Items.IRON_INGOT
         || item == Items.IRON_ORE
         || item == Items.DEEPSLATE_IRON_ORE) {
         return OreType.IRON;
      } else if (item == Items.REDSTONE || item == Items.REDSTONE_BLOCK || item == Items.REDSTONE_ORE || item == Items.DEEPSLATE_REDSTONE_ORE) {
         return OreType.REDSTONE;
      } else if (item == Items.LAPIS_LAZULI || item == Items.LAPIS_BLOCK || item == Items.LAPIS_ORE || item == Items.DEEPSLATE_LAPIS_ORE) {
         return OreType.LAPIS;
      } else if (item == Items.COAL || item == Items.COAL_BLOCK || item == Items.COAL_ORE || item == Items.DEEPSLATE_COAL_ORE) {
         return OreType.COAL;
      } else if (item == Items.RAW_COPPER
         || item == Items.RAW_COPPER_BLOCK
         || item == Items.COPPER_BLOCK
         || item == Items.COPPER_INGOT
         || item == Items.COPPER_ORE
         || item == Items.DEEPSLATE_COPPER_ORE) {
         return OreType.COPPER;
      } else if (item == Items.QUARTZ || item == Items.QUARTZ_BLOCK || item == Items.NETHER_QUARTZ_ORE) {
         return OreType.QUARTZ;
      } else if (item == Items.AMETHYST_SHARD
         || item == Items.AMETHYST_BLOCK
         || item == Items.AMETHYST_CLUSTER
         || item == Items.BUDDING_AMETHYST
         || item == Items.SMALL_AMETHYST_BUD
         || item == Items.MEDIUM_AMETHYST_BUD
         || item == Items.LARGE_AMETHYST_BUD) {
         return OreType.AMETHYST;
      } else {
         return item != Items.OBSIDIAN && item != Items.CRYING_OBSIDIAN ? null : OreType.OBSIDIAN;
      }
   }

   private static void handleSectorBorderAndRetreat(MinecraftClient client, ClientPlayerEntity player, ClientWorld world) {
      boolean bossBarSector = isSectorBossBarActive(client);
      boolean nationClaimBar = isNationClaimBossBarActive(client);
      BlockPos here = player.getBlockPos();
      if (tickCounter % 10L == 0L && Barrier.look(world, here, AutoMinerClient.getConfig(), tickCounter)) {
         forgetChecks();
         path.clear();
         veinQueue.removeIf(AutoMinerEngine::isBeyondBorder);
         oreMemory.keySet().removeIf(AutoMinerEngine::isBeyondBorder);
         if (activeOreTarget != null && isBeyondBorder(activeOreTarget)) {
            activeOreTarget = null;
         }
      }

      // Wzdłuż ściany można kopać. Odchodzi dopiero, gdy idzie prosto na nią albo jest tuż obok.
      Direction wallDir = Barrier.distance(here, tunnelDir) <= WALL_AHEAD ? tunnelDir : Barrier.nearest(here, WALL_BESIDE);
      if (wallDir == null && sectorEscaping) {
         wallDir = Barrier.nearest(here, WALL_AHEAD);
      }

      boolean inBorderZone = bossBarSector || wallDir != null || escapingNationClaim && nationClaimBar;
      if (borderBlockedDir != null && tickCounter > borderBlockedUntilTick) {
         borderBlockedDir = null;
         borderTriggerPos = null;
      }

      if (borderBlockedDir != null && !sectorEscaping && borderTriggerPos != null && player.getBlockPos().getSquaredDistance(borderTriggerPos) > 576.0) {
         borderBlockedDir = null;
         borderTriggerPos = null;
      }

      if (protectedHitsRecent > 0 && tickCounter - lastProtectedHitTick > 120L) {
         protectedHitsRecent = 0;
      }

      BlockPos curBlock = player.getBlockPos();
      if (noBreakAnchorPos == null || curBlock.getSquaredDistance(noBreakAnchorPos) >= 9.0) {
         noBreakAnchorPos = curBlock.toImmutable();
         noBreakMiningTicks = 0;
      } else if (state == State.TUNNELING
         || state == State.MINING_ORE
         || state == State.AVOIDING
         || state == State.COLLECTING
         || state == State.BLOCKED
         || miningPos != null) {
         noBreakMiningTicks++;
         if (noBreakMiningTicks >= 200) {
            noBreakMiningTicks = 0;
            noBreakAnchorPos = curBlock.toImmutable();
            if (nationClaimBar) {
               escapingNationClaim = true;
            }

            if (sectorEscaping) {
               sectorEscapeTicks = 0;
               sectorEscapeTry++;

               Direction nextEscape = switch (sectorEscapeTry % 3) {
                  case 1 -> tunnelDir.rotateYClockwise();
                  case 2 -> tunnelDir.getOpposite();
                  default -> tunnelDir.rotateYCounterclockwise();
               };
               if (isTowardsBorder(here, nextEscape)) {
                  nextEscape = nextEscape.getOpposite();
               }

               tunnelDir = nextEscape;
               path.clear();
               veinQueue.clear();
               activeOreTarget = null;
               cancelMining(client);
               notifyPlayer(client, "§b[AutoMiner] §610s bez niszczenia (ochrona/teren państwa) — zmieniam kierunek na: " + directionLabel(tunnelDir));
            } else {
               nextSectorTurnTick = 0L;
               turnAwayFromBorder(client, nationClaimBar ? "teren państwa (10s bez niszczenia)" : "brak możliwości niszczenia (10s)");
            }

            return;
         }
      }

      if (inBorderZone && !sectorEscaping && tickCounter >= nextSectorTurnTick) {
         turnAwayFromBorder(client, wallDir != null ? "ściana sektora" : "sektor na bossbarze", wallDir);
      } else if (sectorEscaping) {
         sectorEscapeTicks++;
         int room = Barrier.distance(here, tunnelDir.getOpposite());
         if (room != Integer.MAX_VALUE && room > escapeRoom) {
            // Idzie w dobrą stronę, tylko w twardej skale trwa to dłużej.
            escapeRoom = room;
            sectorEscapeTicks = 0;
         }

         if (inBorderZone) {
            sectorClearTicks = 0;
            detail = (escapingNationClaim ? "uciekam z terenu państwa → " : "uciekam z sektora → ") + directionLabel(tunnelDir);
            if (sectorEscapeTicks >= 110) {
               sectorEscapeTicks = 0;
               sectorEscapeTry++;

               Direction nextEscape = switch (sectorEscapeTry % 3) {
                  case 1 -> tunnelDir.rotateYClockwise();
                  case 2 -> tunnelDir.getOpposite();
                  default -> tunnelDir.rotateYCounterclockwise();
               };
               if (isTowardsBorder(here, nextEscape)) {
                  nextEscape = nextEscape.getOpposite();
               }

               tunnelDir = nextEscape;
               path.clear();
               cancelMining(client);
               notifyPlayer(client, "§b[AutoMiner] §6Nadal strefa ochronna — próbuję uciec na: " + directionLabel(tunnelDir));
            }
         } else {
            sectorClearTicks++;
            detail = (escapingNationClaim ? "oddalam się od terenu (" : "oddalam się od sektora (") + sectorClearTicks + "/50)";
            if (sectorClearTicks >= 50) {
               boolean wasClaim = escapingNationClaim;
               sectorEscaping = false;
               escapingNationClaim = false;
               sectorEscapeTicks = 0;
               sectorClearTicks = 0;
               sectorEscapeTry = 0;
               nextSectorTurnTick = tickCounter + 40L;
               Direction awayFromBorder = tunnelDir;
               Direction right = awayFromBorder.rotateYClockwise();
               Direction left = awayFromBorder.rotateYCounterclockwise();
               avoidSideBias = -avoidSideBias;
               Direction chosen = avoidSideBias >= 0 ? right : left;
               if (isTowardsBorder(here, chosen)) {
                  chosen = chosen == right ? left : right;
                  if (isTowardsBorder(here, chosen)) {
                     // Róg sektora: dalej prosto, od ściany.
                     chosen = awayFromBorder;
                  }
               }

               tunnelDir = chosen;
               path.clear();
               notifyPlayer(
                  client, "§b[AutoMiner] §aBezpiecznie poza " + (wasClaim ? "terenem państwa" : "sektorem") + " → kopię na: " + directionLabel(tunnelDir)
               );
            }
         }
      }
   }

   /** Za zamkniętą granicą nie ma czego szukać, nawet jeśli widać stamtąd rudy. */
   private static boolean isBeyondBorder(BlockPos pos) {
      return Barrier.isBeyond(pos, WALL_BESIDE + 2)
         || borderBlockedDir != null && borderTriggerPos != null && forwardProgress(borderTriggerPos, pos, borderBlockedDir) >= -1;
   }

   private static boolean isTowardsBorder(BlockPos feet, Direction dir) {
      return dir == borderBlockedDir || Barrier.distance(feet, dir) <= 2 * WALL_AHEAD;
   }

   private static void turnAwayFromBorder(MinecraftClient client, String reason) {
      turnAwayFromBorder(client, reason, null);
   }

   /** {@code wall}: strona, po której stoi ściana. Bez niej granica jest tam, dokąd bot właśnie kopał. */
   private static void turnAwayFromBorder(MinecraftClient client, String reason, Direction wall) {
      if (!sectorEscaping && tickCounter >= nextSectorTurnTick) {
         oreMemory.clear();
         Bridge.reset();
         borderBlockedDir = wall != null ? wall : tunnelDir;
         borderBlockedUntilTick = tickCounter + 1200L;
         // Ścianę pamięta Barrier, razem z miejscem, w którym naprawdę stoi.
         borderTriggerPos = client.player != null && wall == null ? client.player.getBlockPos().toImmutable() : null;
         tunnelDir = borderBlockedDir.getOpposite();
         escapeRoom = 0;
         sectorEscaping = true;
         if (isNationClaimBossBarActive(client)) {
            escapingNationClaim = true;
         }

         sectorEscapeTicks = 0;
         sectorClearTicks = 0;
         sectorEscapeTry = 0;
         nextSectorTurnTick = tickCounter + 60L;
         protectedHitsRecent = 0;
         noBreakMiningTicks = 0;
         consecutiveLateralDetours = 0;
         detourYHoldTicks = 0;
         waterEscapeTicks = 0;
         fallingPileCol = null;
         fallingPileHoldUntilTick = 0L;
         path.clear();
         veinQueue.clear();
         activeOreTarget = null;
         stuckBreakTarget = null;
         dropSpawnWaitTicks = 0;
         dropSpawnWaitPos = null;
         antiXrayHoldTicks = 0;
         resetActiveDropState();
         cancelMining(client);
         state = State.AVOIDING;
         detail = (escapingNationClaim ? "uciekam z terenu państwa → " : "uciekam z sektora → ") + directionLabel(tunnelDir);
         notifyPlayer(client, "§b[AutoMiner] §6Wykryto: " + reason + " §7— zmieniam kierunek i idę dalej!");
      }
   }

   private static boolean isNationClaimBossBarActive(MinecraftClient client) {
      if (client != null && client.inGameHud != null && client.inGameHud.getBossBarHud() != null) {
         Map<UUID, ClientBossBar> bars = ((BossBarHudAccessor)client.inGameHud.getBossBarHud()).autominer$getBossBars();
         if (bars != null && !bars.isEmpty()) {
            for (ClientBossBar bar : bars.values()) {
               if (bar != null && bar.getName() != null) {
                  String clean = normalizePolish(bar.getName().getString());
                  if (clean.contains("teren panstw")
                     || clean.contains("teren klan")
                     || clean.contains("terytorium")
                     || clean.contains("cuboid")
                     || clean.contains("dzialk")) {
                     return true;
                  }
               }
            }

            return false;
         } else {
            return false;
         }
      } else {
         return false;
      }
   }

   private static boolean isSectorBossBarActive(MinecraftClient client) {
      if (client != null && client.inGameHud != null && client.inGameHud.getBossBarHud() != null) {
         Map<UUID, ClientBossBar> bars = ((BossBarHudAccessor)client.inGameHud.getBossBarHud()).autominer$getBossBars();
         if (bars != null && !bars.isEmpty()) {
            for (ClientBossBar bar : bars.values()) {
               if (bar != null && bar.getName() != null) {
                  String clean = normalizePolish(bar.getName().getString());
                  if (clean.contains("sektor")
                     || clean.contains("granic")
                     || clean.contains("border")
                     || clean.contains("nie mozesz niszczyc")
                     || clean.contains("ochrona stref")) {
                     return true;
                  }
               }
            }

            return false;
         } else {
            return false;
         }
      } else {
         return false;
      }
   }

   private static String normalizePolish(String raw) {
      if (raw == null) {
         return "";
      } else {
         String s = raw.replaceAll("§.", "").toLowerCase(Locale.ROOT);
         return s.replace('ą', 'a')
            .replace('ć', 'c')
            .replace('ę', 'e')
            .replace('ł', 'l')
            .replace('ń', 'n')
            .replace('ó', 'o')
            .replace('ś', 's')
            .replace('ź', 'z')
            .replace('ż', 'z');
      }
   }

   /** Nie ma którędy iść: most w stronę, w którą jest najbliżej, a przy podobnej odległości na wprost. */
   private static boolean bridgeAnywhere(MinecraftClient client, ClientWorld world, BlockPos feet) {
      if (client.player == null) {
         return false;
      }

      Direction best = null;
      int bestGap = Integer.MAX_VALUE;
      for (Direction d : new Direction[]{tunnelDir, tunnelDir.rotateYClockwise(), tunnelDir.rotateYCounterclockwise(), tunnelDir.getOpposite()}) {
         if (d == borderBlockedDir) {
            continue;
         }

         if (canStepBetween(world, feet, feet.offset(d), AutoMinerClient.getConfig())) {
            // Jest zwykłe przejście, ale liczy się tylko takie, które dokądś prowadzi.
            BlockPos far = feet;
            int steps = 0;
            while (steps < 6 && canStepBetween(world, far, far.offset(d), AutoMinerClient.getConfig())) {
               far = far.offset(d);
               steps++;
            }

            if (steps >= 6) {
               return false;
            }

            continue;
         }

         int gap = Bridge.gap(world, feet, d) + (d == tunnelDir ? 0 : d == tunnelDir.getOpposite() ? 8 : 3);
         if (Bridge.gap(world, feet, d) > 0 && gap < bestGap) {
            bestGap = gap;
            best = d;
         }
      }

      if (best == null || !Bridge.start(client, client.player, world, feet, best, 24, tickCounter)) {
         return false;
      }

      tunnelDir = best;
      Bridge.tick(client, client.player, world, tickCounter);
      return true;
   }

   private static boolean isDirRecentlyFailed(Direction dir) {
      Long until = recentFailedDirs.get(dir);
      return until != null && until > tickCounter;
   }

   private static void rotateToBestOpenDirection(ClientWorld world, BlockPos feet, AutoMinerConfig config, MinecraftClient client) {
      rotateToBestOpenDirection(world, feet, config, client, false);
   }

   private static void rotateToBestOpenDirection(ClientWorld world, BlockPos feet, AutoMinerConfig config, MinecraftClient client, boolean allowBorderFallback) {
      if (!allowBorderFallback && tickCounter < nextRotateDirTick) {
         cancelMining(client);
         releaseMovementKeys(client);
      } else {
         cancelMining(client);
         if (bridgeAnywhere(client, world, feet)) {
            return;
         }

         recentFailedDirs.put(tunnelDir, tickCounter + 80L);
         consecutiveLateralDetours = 0;
         Direction right = tunnelDir.rotateYClockwise();
         Direction left = tunnelDir.rotateYCounterclockwise();
         Direction back = tunnelDir.getOpposite();
         Direction[] candidates = avoidSideBias >= 0 ? new Direction[]{right, left, back, tunnelDir} : new Direction[]{left, right, back, tunnelDir};
         int stairDy = Integer.compare(baseY, feet.getY());
         boolean activeSectorBar = isSectorBossBarActive(client);
         Direction bestNormalDir = null;
         int bestNormalOpen = 0;
         int bestNormalScore = Integer.MIN_VALUE;
         Direction bestBorderDir = null;
         int bestBorderOpen = 0;
         int bestBorderScore = Integer.MIN_VALUE;

         for (Direction d : candidates) {
            int open = 0;
            BlockPos prev = feet;

            for (int step = 1; step <= 5; step++) {
               BlockPos flat = prev.offset(d);
               BlockPos stair = stairDy != 0 ? prev.offset(d).up(stairDy) : null;
               BlockPos stepUp = prev.offset(d).up();
               BlockPos stepDown = prev.offset(d).down();
               if (stair != null && canStepBetween(world, prev, stair, config)) {
                  open += 3;
                  prev = stair;
               } else if (canStepBetween(world, prev, flat, config)) {
                  open += 2;
                  prev = flat;
               } else if (canStepBetween(world, prev, stepUp, config)) {
                  open++;
                  prev = stepUp;
               } else {
                  if (!canStepBetween(world, prev, stepDown, config)) {
                     break;
                  }

                  open++;
                  prev = stepDown;
               }
            }

            int score = open * 10;
            if (isDirRecentlyFailed(d)) {
               score -= 80;
            }

            if (d == tunnelDir) {
               score -= 40;
            }

            boolean isBorderDir = (d == borderBlockedDir || Barrier.distance(feet, d) <= WALL_AHEAD) && (!allowBorderFallback || activeSectorBar);
            if (isBorderDir) {
               if (!activeSectorBar && open > 0 && score > bestBorderScore) {
                  bestBorderScore = score;
                  bestBorderOpen = open;
                  bestBorderDir = d;
               }
            } else if (open > 0 && score > bestNormalScore) {
               bestNormalScore = score;
               bestNormalOpen = open;
               bestNormalDir = d;
            }
         }

         Direction chosenDir = null;
         if (bestNormalDir != null && bestNormalOpen > 0) {
            chosenDir = bestNormalDir;
         } else if (bestBorderDir != null && bestBorderOpen > 0) {
            chosenDir = bestBorderDir;
            borderBlockedDir = null;
            borderTriggerPos = null;
         }

         if (chosenDir == null && tickCounter > pilesAllowedUntil) {
            for (Direction d : HORIZONTAL_DIRS) {
               if (isTallPile(world, feet.offset(d))) {
                  // Wokół sam żwir, więc trzeba się przez niego przekopać.
                  pilesAllowedUntil = tickCounter + 120L;
                  forgetChecks();
                  return;
               }
            }
         }

         if (chosenDir == null) {
            tempBlocked.clear();
            if (waterEscapeTicks == 0) {
               waterEscapeTicks = 80;
               forgetChecks();

               for (Direction d : candidates) {
                  if (d != borderBlockedDir || !activeSectorBar) {
                     for (int dy : new int[]{0, 1, -1}) {
                        BlockPos cand = feet.offset(d).up(dy);
                        if (canStepBetween(world, feet, cand, config)) {
                           path.clear();
                           path.add(cand);
                           tunnelDir = d;
                           detourYHoldTicks = 45;
                           nextRotateDirTick = tickCounter + 5L;
                           state = State.AVOIDING;
                           detail = "wychodzę z wody → " + directionLabel(d);
                           aimAngles(tunnelDir.getPositiveHorizontalDegrees(), dy > 0 ? -15.0F : (dy < 0 ? 20.0F : 8.0F), 22.0F, 620.0F);
                           return;
                        }
                     }
                  }
               }
            }

            for (int dyx : new int[]{1, -1}) {
               for (Direction dx : candidates) {
                  if (dx != borderBlockedDir || !activeSectorBar) {
                     BlockPos stepx = feet.offset(dx).up(dyx);
                     if (canStepBetween(world, feet, stepx, config)) {
                        path.clear();
                        path.add(stepx);
                        BlockPos follow = stepx.offset(dx);
                        if (canStepBetween(world, stepx, follow, config)) {
                           path.add(follow);
                        }

                        tunnelDir = dx;
                        detourYHoldTicks = 45;
                        nextRotateDirTick = tickCounter + 5L;
                        state = State.AVOIDING;
                        detail = dyx > 0 ? "wspinam się ↑ " + directionLabel(dx) : "schodzę ↓ " + directionLabel(dx);
                        aimAngles(tunnelDir.getPositiveHorizontalDegrees(), dyx > 0 ? -15.0F : 20.0F, 22.0F, 620.0F);
                        return;
                     }
                  }
               }
            }

            chosenDir = null;
            long oldestFail = Long.MAX_VALUE;

            for (Direction dxx : new Direction[]{right, back, left}) {
               if (dxx != borderBlockedDir || !activeSectorBar) {
                  long exp = recentFailedDirs.getOrDefault(dxx, 0L);
                  if (exp < oldestFail) {
                     oldestFail = exp;
                     chosenDir = dxx;
                  }
               }
            }

            if (chosenDir == null) {
               chosenDir = right;
            }
         }

         Direction prevDir = tunnelDir;
         tunnelDir = chosenDir;
         nextRotateDirTick = tickCounter + 5L;
         path.clear();
         BlockPos seedFlat = feet.offset(chosenDir);
         BlockPos seedStair = stairDy != 0 ? feet.offset(chosenDir).up(stairDy) : null;
         BlockPos seedUp = feet.offset(chosenDir).up();
         BlockPos seedDown = feet.offset(chosenDir).down();
         BlockPos firstSeed = null;
         if (seedStair != null && canStepBetween(world, feet, seedStair, config)) {
            firstSeed = seedStair;
         } else if (canStepBetween(world, feet, seedFlat, config)) {
            firstSeed = seedFlat;
         } else if (canStepBetween(world, feet, seedUp, config)) {
            firstSeed = seedUp;
         } else if (canStepBetween(world, feet, seedDown, config)) {
            firstSeed = seedDown;
         }

         if (firstSeed != null) {
            path.add(firstSeed);
            if (firstSeed.getY() != baseY) {
               detourYHoldTicks = Math.max(detourYHoldTicks, 35);
            }
         }

         state = State.AVOIDING;
         if (firstSeed == null) {
            // Nigdzie nie ma przejścia. Próbuje dalej, ale nie kręci się w miejscu.
            detail = "szukam przejścia";
            nextRotateDirTick = tickCounter + 10L;
            aimActive = false;
            releaseMovementKeys(client);
            return;
         }

         detail = "zmiana kierunku → " + directionLabel(tunnelDir);
         aimAngles(tunnelDir.getPositiveHorizontalDegrees(), activeEffLevel >= 6 ? 26.5F : 8.0F, 22.0F, 620.0F);
         if (tunnelDir != prevDir && tickCounter - lastRotateNotifyTick >= 60L) {
            lastRotateNotifyTick = tickCounter;
            notifyPlayer(client, "§b[AutoMiner] §eBrak przejścia — skręcam: " + directionLabel(tunnelDir));
         }
      }
   }

   private static void checkGlobalStuckBubble(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config) {
      double x = player.getX();
      double y = player.getY();
      double z = player.getZ();
      if (Double.isNaN(anchorX)) {
         anchorX = x;
         anchorY = y;
         anchorZ = z;
         anchorTick = tickCounter;
         stuckRecoveryStage = 0;
      } else {
         double dSq = (x - anchorX) * (x - anchorX) + (z - anchorZ) * (z - anchorZ);
         double dY = Math.abs(y - anchorY);
         if (!(dSq > 4.0) && !(dY >= 1.5)) {
            if (miningPos != null && miningHitTicks >= 2 && client.interactionManager != null && client.interactionManager.isBreakingBlock()) {
               BlockState ms = world.getBlockState(miningPos);
               float bd = ms.calcBlockBreakingDelta(player, world, miningPos);
               int expectedTicks = bd > 1.0E-4F ? (int)Math.ceil(1.0F / bd) : 60;
               if (bd > 0.0F && bd < 0.06F && miningTicks <= expectedTicks + 25) {
                  anchorTick = tickCounter;
                  return;
               }
            }

            long stalledTicks = tickCounter - anchorTick;
            BlockPos feet = player.getBlockPos();
            if (stuckRecoveryStage == 0 && stalledTicks >= 30L) {
               stuckRecoveryStage = 1;
               recenterTicks = 0;
               cornerRecenterTicks = 0;
               cornerRecenterBlock = null;
               miningMissTicks = 0;
               BlockPos rayBlocker = findImmediateRaycastBlocker(client, player, world, feet, config);
               if (rayBlocker == null) {
                  rayBlocker = findBlockingCollisionBlock(world, player, config);
               }

               if (rayBlocker != null && !path.isEmpty()) {
                  BlockPos nextStep = path.peekFirst();
                  if (nextStep.getY() > feet.getY() && rayBlocker.equals(nextStep.down())) {
                     rayBlocker = null;
                  }
               }

               if (rayBlocker != null) {
                  stuckBreakTarget = rayBlocker;
                  stuckBreakTicks = 0;
                  releaseMovementKeys(client);
               } else {
                  Direction[] jumpDirs = new Direction[]{tunnelDir, player.getHorizontalFacing()};

                  for (Direction jd : jumpDirs) {
                     if (canSafeJumpForwardStep(world, feet, jd, config)) {
                        path.clear();
                        BlockPos step = feet.offset(jd).up();
                        path.add(step);
                        BlockPos follow = step.offset(jd);
                        if (canStepBetween(world, step, follow, config)) {
                           path.add(follow);
                        }

                        detourYHoldTicks = 30;
                        return;
                     }
                  }

                  path.clear();
                  steadyTunnelFallback = false;
               }
            } else if (stuckRecoveryStage <= 1 && stalledTicks >= 52L) {
               stuckRecoveryStage = 2;
               boolean hadSpecificTarget = activeOreTarget != null || activeDropEntityId != -1 || stuckBreakTarget != null;
               if (activeOreTarget != null) {
                  postponeOre(activeOreTarget);
                  activeOreTarget = null;
               }

               if (activeDropEntityId != -1) {
                  ignoredDropIds.put(activeDropEntityId, tickCounter + 160L);
                  dropFailCount.merge(activeDropEntityId, 1, Integer::sum);
                  resetActiveDropState();
               }

               if (stuckBreakTarget != null) {
                  markTempBlocked(stuckBreakTarget, 120L);
                  stuckBreakTarget = null;
                  stuckBreakTicks = 0;
               }

               path.clear();
               recenterTicks = 0;
               cornerRecenterTicks = 0;
               cornerRecenterBlock = null;
               miningMissTicks = 0;
               steadyTunnelFallback = false;
               cancelMining(client);
               if (!hadSpecificTarget || !canStepBetween(world, feet, feet.offset(tunnelDir), config)) {
                  nextRotateDirTick = 0L;
                  rotateToBestOpenDirection(world, feet, config, client, false);
               }
            } else {
               if (stalledTicks >= 82L) {
                  stuckRecoveryStage = 0;
                  // Ruda, z którą nie wyszło już kilka razy, zostaje pominięta. Inaczej bot wracałby do niej bez końca.
                  tempBlocked.keySet().removeIf(p -> oreFails.getOrDefault(p, 0) < 3);
                  recentFailedDirs.clear();
                  path.clear();
                  stuckBreakTarget = null;
                  stuckBreakTicks = 0;
                  recenterTicks = 0;
                  cornerRecenterTicks = 0;
                  cornerRecenterBlock = null;
                  miningMissTicks = 0;
                  steadyTunnelFallback = false;
                  cancelMining(client);
                  rotateToBestOpenDirection(world, feet, config, client, true);
                  if (path.isEmpty()) {
                     for (BlockPos cand : new BlockPos[]{feet.offset(tunnelDir).up(), feet.offset(tunnelDir)}) {
                        BlockState cs = world.getBlockState(cand);
                        if (!cs.isAir() && !isPassable(world, cand, cs) && isSafeToBreak(world, cand, config)) {
                           stuckBreakTarget = cand.toImmutable();
                           stuckBreakTicks = 0;
                           break;
                        }
                     }
                  }

                  anchorX = x;
                  anchorY = y;
                  anchorZ = z;
                  anchorTick = tickCounter;
               }
            }
         } else {
            anchorX = x;
            anchorY = y;
            anchorZ = z;
            anchorTick = tickCounter;
            stuckRecoveryStage = 0;
         }
      }
   }

   private static BlockPos findImmediateRaycastBlocker(
      MinecraftClient client, ClientPlayerEntity player, ClientWorld world, BlockPos feet, AutoMinerConfig config
   ) {
      if ((client.currentScreen == null ? client.crosshairTarget : player.raycast(3.0, 1.0F, false)) instanceof BlockHitResult bhr
         && bhr.getType() == Type.BLOCK) {
         BlockPos hp = bhr.getBlockPos();
         BlockState hs = world.getBlockState(hp);
         if (hp.getY() >= feet.getY()
            && hp.getY() <= feet.getY() + 1
            && player.getEyePos().squaredDistanceTo(Vec3d.ofCenter(hp)) <= 9.0
            && (!isPassable(world, hp, hs) || isOutlineOnlySoftBlock(world, hp, hs))
            && isSafeToBreak(world, hp, config)) {
            return hp.toImmutable();
         }
      }

      return null;
   }

   private static boolean isDropIgnored(int entityId) {
      Long until = ignoredDropIds.get(entityId);
      return until != null && until > tickCounter;
   }

   private static boolean isExactDropGoal(BlockPos goal, ItemEntity drop) {
      BlockPos dropBlock = drop.getBlockPos();
      double dy = drop.getY() - goal.getY();
      if (!(dy < -0.35) && !(dy > 1.85)) {
         if (goal.getX() == dropBlock.getX() && goal.getZ() == dropBlock.getZ()) {
            return true;
         } else {
            double dx = goal.getX() + 0.5 - drop.getX();
            double dz = goal.getZ() + 0.5 - drop.getZ();
            return dx * dx + dz * dz <= 0.42250000000000004;
         }
      } else {
         return false;
      }
   }

   private static boolean isPathNearDrop(BlockPos goal, ItemEntity drop, boolean requireExact) {
      if (requireExact) {
         return isExactDropGoal(goal, drop);
      } else {
         double dx = goal.getX() + 0.5 - drop.getX();
         double dz = goal.getZ() + 0.5 - drop.getZ();
         double dy = drop.getY() - goal.getY();
         return Math.abs(dx) <= 1.2 && Math.abs(dz) <= 1.2 && dy >= -0.55 && dy <= 2.15;
      }
   }

   private static void tickTunnelMining(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config) {
      BlockPos feet = player.getBlockPos();
      if (!path.isEmpty() && !isPathStillSafe(world, feet, path, config)) {
         path.clear();
         cancelMining(client);
      }

      if (path.isEmpty() && (feet.getY() == baseY || detourYHoldTicks > 0)) {
         BlockPos ahead1 = feet.offset(tunnelDir);
         if (canStepBetween(world, feet, ahead1, config)) {
            consecutiveLateralDetours = 0;
            tickFastStraightTunnel(client, player, world, feet, ahead1, config);
            return;
         }

         // Krótka dziura na wprost: szybciej i prościej przejść po własnym moście niż krążyć po jaskini.
         if (Bridge.start(client, player, world, feet, tunnelDir, 12, tickCounter)) {
            Bridge.tick(client, player, world, tickCounter);
            return;
         }
      }

      if (path.isEmpty()) {
         if (feet.getY() != baseY && detourYHoldTicks == 0) {
            int dy = Integer.compare(baseY, feet.getY());
            List<BlockPos> straightStairs = new ArrayList<>(3);
            BlockPos curStair = feet;

            for (int step = 0; step < 3 && curStair.getY() != baseY; step++) {
               BlockPos nextStair = null;
               if (dy < 0) {
                  int remainDrop = Math.min(3, curStair.getY() - baseY);

                  for (int dropH = remainDrop; dropH >= 1; dropH--) {
                     BlockPos candDrop = curStair.offset(tunnelDir).down(dropH);
                     if (canStepBetween(world, curStair, candDrop, config)) {
                        nextStair = candDrop;
                        break;
                     }
                  }
               } else {
                  BlockPos candUp = curStair.offset(tunnelDir).up(dy);
                  if (canStepBetween(world, curStair, candUp, config)) {
                     nextStair = candUp;
                  }
               }

               if (nextStair == null) {
                  break;
               }

               straightStairs.add(nextStair);
               curStair = nextStair;
            }

            if (!straightStairs.isEmpty()) {
               consecutiveLateralDetours = 0;
               path.addAll(straightStairs);
               state = State.TUNNELING;
               boolean dropping = straightStairs.get(0).getY() <= feet.getY() - 2;
               detail = (dropping ? "zeskakuję → Y=" : "schodki → Y=") + baseY + " (" + feet.getY() + ")";
            } else {
               BlockPos quickStep = null;
               Direction[] stepOrder = new Direction[]{tunnelDir.rotateYClockwise(), tunnelDir.rotateYCounterclockwise(), tunnelDir.getOpposite()};

               for (Direction d : stepOrder) {
                  if (dy >= 0) {
                     BlockPos cand = feet.offset(d).up(dy);
                     if (canStepBetween(world, feet, cand, config)) {
                        quickStep = cand;
                        break;
                     }
                  } else {
                     int remainDrop = Math.min(3, feet.getY() - baseY);

                     for (int dropHx = remainDrop; dropHx >= 1; dropHx--) {
                        BlockPos cand = feet.offset(d).down(dropHx);
                        if (canStepBetween(world, feet, cand, config)) {
                           quickStep = cand;
                           break;
                        }
                     }

                     if (quickStep != null) {
                        break;
                     }
                  }
               }

               if (quickStep != null) {
                  path.add(quickStep);
                  state = State.AVOIDING;
                  detail = "schodki → Y=" + baseY + " (" + feet.getY() + ")";
               } else {
                  List<BlockPos> returnPath = findSafeForwardDetour(world, feet, config, true);
                  if (returnPath != null && !returnPath.isEmpty()) {
                     path.addAll(returnPath);
                     state = State.AVOIDING;
                     detail = "schodki → Y=" + baseY + " (" + feet.getY() + ")";
                  } else {
                     List<BlockPos> horizEscape = findSafeForwardDetour(world, feet, config, false);
                     if (horizEscape == null || horizEscape.isEmpty()) {
                        rotateToBestOpenDirection(world, feet, config, client);
                        return;
                     }

                     path.addAll(horizEscape);
                     detourYHoldTicks = 45;
                     state = State.AVOIDING;
                     detail = "omijam przeszkodę → " + directionLabel(tunnelDir);
                  }
               }
            }
         }

         if (path.isEmpty()) {
            List<BlockPos> detour = findSafeForwardDetour(world, feet, config, false);
            if (detour == null || detour.isEmpty()) {
               rotateToBestOpenDirection(world, feet, config, client);
               return;
            }

            BlockPos goal = detour.get(detour.size() - 1);
            if (goal.getY() != baseY) {
               detourYHoldTicks = Math.max(detourYHoldTicks, 32);
            }

            path.addAll(detour);
            state = State.AVOIDING;
            detail = goal.getY() > feet.getY() ? "przeskakuję przeszkodę ↑" : "omijam zagrożenie";
         }
      }

      followPathStep(client, player, world, config);
   }

   private static void tickFastStraightTunnel(
      MinecraftClient client, ClientPlayerEntity player, ClientWorld world, BlockPos feet, BlockPos ahead1, AutoMinerConfig config
   ) {
      state = State.TUNNELING;
      detail = directionLabel(tunnelDir) + " Y=" + (feet.getY() == baseY ? baseY : feet.getY());
      if (tickCounter - lastFastTunnelTick > 2L) {
         steadyTunnelMissTicks = 0;
         steadyTunnelFallback = false;
      }

      lastFastTunnelTick = tickCounter;

      for (BlockPos selfPos : new BlockPos[]{feet.up(), feet}) {
         if ((!selfPos.equals(feet) || isSafeFloor(world, feet.down(), config))
            && !isPassable(world, selfPos, world.getBlockState(selfPos))
            && isSafeToBreak(world, selfPos, config)) {
            releaseMovementKeys(client);
            mineBlock(client, player, world, selfPos, Vec3d.ofCenter(selfPos), config, false, null, 0);
            return;
         }
      }

      BlockPos[] safeCols = new BlockPos[3];
      int safeCount = 0;
      BlockPos prev = feet;

      for (int i = 0; i < tunnelReach; i++) {
         BlockPos col = feet.offset(tunnelDir, i + 1);
         if (!canStepBetween(world, prev, col, config)) {
            break;
         }

         safeCols[safeCount++] = col;
         prev = col;
      }

      boolean ahead1HeadClear = isPassable(world, ahead1.up(), world.getBlockState(ahead1.up()));
      boolean ahead1FeetClear = isPassable(world, ahead1, world.getBlockState(ahead1));
      boolean ahead1Clear = ahead1HeadClear && ahead1FeetClear && canStepBetween(world, feet, ahead1, config);
      boolean ahead2Clear = safeCount >= 2
         && isPassable(world, safeCols[1], world.getBlockState(safeCols[1]))
         && isPassable(world, safeCols[1].up(), world.getBlockState(safeCols[1].up()));
      // Żwir, który po wykopaniu nie spadnie, to zwykły blok i nie ma na co czekać.
      if (isPileFalling(world, ahead1) || collapseTicks(world, ahead1.up()) > 0) {
         float steadyYawSand = computeSteadyTunnelYaw(player, feet);
         BlockPos sandTarget = null;
         if (!ahead1FeetClear && isSafeToBreak(world, ahead1, config)) {
            sandTarget = ahead1;
         } else if (!ahead1HeadClear && isSafeToBreak(world, ahead1.up(), config)) {
            sandTarget = ahead1.up();
         }

         client.options.backKey.setPressed(false);
         client.options.leftKey.setPressed(false);
         client.options.rightKey.setPressed(false);
         client.options.jumpKey.setPressed(false);
         client.options.sneakKey.setPressed(false);
         client.options.sprintKey.setPressed(false);
         double distToSand = forwardDistanceToCenter(player, ahead1, tunnelDir);
         float sandYawErr = Math.abs(MathHelper.wrapDegrees(steadyYawSand - player.getYaw()));
         client.options.forwardKey.setPressed(distToSand > 0.72 && sandYawErr < 25.0F && ahead1Clear);
         moveYaw = tunnelDir.getPositiveHorizontalDegrees();
         if (sandTarget != null) {
            Vec3d calmSandPt = new Vec3d(ahead1.getX() + 0.5, sandTarget.equals(ahead1) ? ahead1.getY() + 0.62 : ahead1.getY() + 1.2, ahead1.getZ() + 0.5);
            mineBlock(client, player, world, sandTarget, calmSandPt, config, false, safeCols, safeCount, false);
         } else {
            cancelMining(client);
            aimAngles(steadyYawSand, 22.0F, 10.0F, 240.0F);
         }

         return;
      }

      Vec3d eye = player.getEyePos();
      BlockPos toMine = null;

      for (int i = 0; i < safeCount; i++) {
         BlockPos col = safeCols[i];
         BlockPos head = col.up();
         if (!isPassable(world, head, world.getBlockState(head))
            && isSafeToBreak(world, head, config)
            && eye.squaredDistanceTo(Vec3d.ofCenter(head)) <= 18.0625) {
            toMine = head;
            break;
         }

         if (!isPassable(world, col, world.getBlockState(col)) && isSafeToBreak(world, col, config) && eye.squaredDistanceTo(Vec3d.ofCenter(col)) <= 18.0625) {
            toMine = col;
            break;
         }
      }

      BlockPos steadyRayPos = null;
      if (toMine != null
         && !steadyTunnelFallback
         && aimedAt(client, player) instanceof BlockHitResult bhr
         && bhr.getType() == Type.BLOCK) {
         BlockPos hp = bhr.getBlockPos();
         BlockState hs = world.getBlockState(hp);
         if (isSafeToBreak(world, hp, config)
            && (isInAllowedTunnelCols(hp, safeCols, safeCount) && !isPassable(world, hp, hs) || isOutlineOnlySoftBlock(world, hp, hs))) {
            steadyRayPos = hp;
         }
      }

      boolean steadyInstamine;
      if (toMine != null) {
         BlockPos toolTarget = steadyRayPos != null ? steadyRayPos : toMine;
         BlockState toolTargetState = world.getBlockState(toolTarget);
         boolean toolTargetIsOre = config.isTargetOreBlock(toolTargetState.getBlock());
         if (selectBestTool(client, player, toolTargetState, toolTargetIsOre)) {
            toolSwitchPauseTicks = 1;
            client.options.attackKey.setPressed(false);
         }

         float breakDelta = toolTargetState.calcBlockBreakingDelta(player, world, toolTarget);
         boolean targetInstamine = breakDelta >= 0.999F || !player.isOnGround() && activeEffLevel >= 6 && breakDelta * 5.0F >= 0.999F;
         if (targetInstamine) {
            lastInstamineTunnelTick = tickCounter;
            steadyInstamine = true;
         } else if (steadyRayPos != null && !steadyRayPos.equals(toMine)) {
            BlockState toMineState = world.getBlockState(toMine);
            float toMineDelta = toMineState.calcBlockBreakingDelta(player, world, toMine);
            boolean toMineInstamine = toMineDelta >= 0.999F || !player.isOnGround() && activeEffLevel >= 6 && toMineDelta * 5.0F >= 0.999F;
            steadyInstamine = tickCounter - lastInstamineTunnelTick <= 25L || toMineInstamine;
         } else {
            steadyInstamine = false;
         }
      } else {
         activeEffLevel = getEnchantLevel(player.getMainHandStack(), "minecraft:efficiency");
         steadyInstamine = activeEffLevel >= 6 || tickCounter - lastInstamineTunnelTick <= 25L;
      }

      if (ahead1Clear) {
         steadyTunnelFallback = false;
         steadyTunnelMissTicks = 0;
      }

      if (!steadyTunnelFallback && ahead1HeadClear && !ahead1FeetClear && safeCount == 1) {
         steadyTunnelFallback = true;
      }

      // Przy tym kącie celownik sam trafia po kolei w górny i dolny blok, więc kamera stoi w miejscu.
      boolean steadyActive = !steadyTunnelFallback;
      float steadyYaw = computeSteadyTunnelYaw(player, feet);
      Direction right = tunnelDir.rotateYClockwise();
      double lateralOffset = Math.abs((player.getX() - (feet.getX() + 0.5)) * right.getOffsetX() + (player.getZ() - (feet.getZ() + 0.5)) * right.getOffsetZ());
      releaseMovementKeys(client);
      if (!ahead1Clear || !player.horizontalCollision && !(lateralOffset > 0.34)) {
         boolean steadyHitSafe = false;
         if (toMine != null) {
            boolean isOre = config.isTargetOreBlock(world.getBlockState(toMine).getBlock());
            if (steadyActive) {
               aimAngles(steadyYaw, 26.5F, 12.0F, 360.0F);
               steadyHitSafe = mineBlock(client, player, world, toMine, null, config, isOre, safeCols, safeCount, true);
               if (steadyHitSafe) {
                  steadyTunnelMissTicks = 0;
               } else if (!ahead1Clear && toolSwitchPauseTicks == 0) {
                  float steadyYawErr = Math.abs(MathHelper.wrapDegrees(steadyYaw - player.getYaw()));
                  float steadyPitchErr = Math.abs(26.5F - player.getPitch());
                  if (steadyYawErr < 10.0F && steadyPitchErr < 8.0F) {
                     steadyTunnelMissTicks++;
                     if (steadyTunnelMissTicks >= 2) {
                        steadyTunnelFallback = true;
                        steadyTunnelMissTicks = 0;
                     }
                  }
               }
            } else {
               VisibleAim vis = findVisibleAimPoint(world, player, eye, toMine);
               if (vis == null && lateralOffset > 0.28) {
                  recenterTicks = 4;
                  cancelMining(client);
                  releaseMovementKeys(client);
                  return;
               }

               Vec3d aimPt = vis != null ? vis.aimPoint : frontFacePoint(toMine, tunnelDir.getOpposite());
               if (vis != null && toMine.getX() == ahead1.getX() && toMine.getZ() == ahead1.getZ()) {
                  double seamY = toMine.getY() > feet.getY() ? toMine.getY() + 0.22 : toMine.getY() + 0.78;
                  Vec3d seamPt = new Vec3d(toMine.getX() + 0.5, seamY, toMine.getZ() + 0.5);
                  if (eye.squaredDistanceTo(seamPt) <= 18.0625) {
                     BlockHitResult seamRay = world.raycast(new RaycastContext(eye, seamPt, ShapeType.OUTLINE, FluidHandling.ANY, player));
                     if (seamRay.getType() == Type.BLOCK && seamRay.getBlockPos().equals(toMine)) {
                        aimPt = seamPt;
                     }
                  }
               }

               mineBlock(client, player, world, toMine, aimPt, config, isOre, safeCols, safeCount, false);
            }
         } else {
            if (!ahead1Clear) {
               if (straightRun) {
                  straightBlocked = true;
                  return;
               }

               cancelMining(client);
               List<BlockPos> detour = findSafeForwardDetour(world, feet, config, false);
               if (detour != null && !detour.isEmpty()) {
                  path.clear();
                  path.addAll(detour);
                  followPathStep(client, player, world, config);
               } else {
                  rotateToBestOpenDirection(world, feet, config, client);
               }

               return;
            }

            cancelMining(client);
            aimAngles(steadyYaw, 26.5F, 12.0F, 360.0F);
         }

         ahead1Clear = isPassable(world, ahead1, world.getBlockState(ahead1))
            && isPassable(world, ahead1.up(), world.getBlockState(ahead1.up()))
            && canStepBetween(world, feet, ahead1, config);
         float yawErr = Math.abs(MathHelper.wrapDegrees(tunnelDir.getPositiveHorizontalDegrees() - player.getYaw()));
         if (ahead1Clear) {
            steerAlongTunnel(client, player, feet);
            boolean canSprint = config.autoSprint
               && (ahead2Clear || steadyInstamine && safeCount >= 2)
               && lateralOffset < 0.28
               && yawErr < 22.0F
               && player.getHungerManager().getFoodLevel() > 6
               && !player.horizontalCollision;
            client.options.sprintKey.setPressed(canSprint);
         } else {
            double distToAhead = forwardDistanceToCenter(player, ahead1, tunnelDir);
            boolean walkCloser = steadyActive && steadyHitSafe ? distToAhead > 0.62 : distToAhead > 0.68;
            if (walkCloser) {
               steerAlongTunnel(client, player, feet);
            }

            client.options.sprintKey.setPressed(false);
         }
      } else {
         cancelMining(client);
         aimAngles(steadyYaw, 26.5F, 12.0F, 360.0F);
         steerTo(client, player, ahead1.getX() + 0.5, ahead1.getZ() + 0.5, false);
      }
   }

   /** Środkiem tunelu. Małe odchylenie poprawia krokiem w bok, nie obrotem. */
   private static void steerAlongTunnel(MinecraftClient client, ClientPlayerEntity player, BlockPos feet) {
      double x = tunnelDir.getOffsetX() == 0 ? feet.getX() + 0.5 : player.getX() + tunnelDir.getOffsetX() * 0.35;
      double z = tunnelDir.getOffsetZ() == 0 ? feet.getZ() + 0.5 : player.getZ() + tunnelDir.getOffsetZ() * 0.35;
      steer(client, player, yawTo(player, x, z));
   }

   private static float computeSteadyTunnelYaw(ClientPlayerEntity player, BlockPos feet) {
      return tunnelDir.getPositiveHorizontalDegrees();
   }

   private static Vec3d frontFacePoint(BlockPos pos, Direction face) {
      return Vec3d.ofCenter(pos).add(face.getOffsetX() * 0.45, face.getOffsetY() * 0.45, face.getOffsetZ() * 0.45);
   }

   private static double forwardDistanceToCenter(ClientPlayerEntity player, BlockPos target, Direction dir) {
      return (target.getX() + 0.5 - player.getX()) * dir.getOffsetX() + (target.getZ() + 0.5 - player.getZ()) * dir.getOffsetZ();
   }

   private static void followPathStep(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config) {
      if (path.isEmpty()) {
         releaseControls(client);
      } else {
         BlockPos feet = player.getBlockPos();
         if (runStraight(client, player, world, feet, config)) {
            return;
         }

         BlockPos next = path.peekFirst();

         for (BlockPos selfPos : new BlockPos[]{feet.up(), feet}) {
            if ((!selfPos.equals(feet) || isSafeFloor(world, feet.down(), config))
               && !isPassable(world, selfPos, world.getBlockState(selfPos))
               && isSafeToBreak(world, selfPos, config)) {
               releaseMovementKeys(client);
               mineBlock(client, player, world, selfPos, Vec3d.ofCenter(selfPos), config, false, null, 0);
               return;
            }
         }

         BlockPos secondStep = peekSecondStep();
         if (secondStep != null && feet.equals(secondStep)) {
            path.pollFirst();
            walkStepTicks = 0;
            lastWalkStep = null;
            next = path.peekFirst();
         }

         if (feet.equals(next)) {
            double dx = next.getX() + 0.5 - player.getX();
            double dz = next.getZ() + 0.5 - player.getZ();
            boolean turningCorner = false;
            if (path.size() > 1) {
               Iterator<BlockPos> it = path.iterator();
               it.next();
               BlockPos next2 = it.next();
               double vx = player.getVelocity().x;
               double vz = player.getVelocity().z;
               int stepDx = next2.getX() - next.getX();
               int stepDz = next2.getZ() - next.getZ();
               if (stepDx != 0 && Math.abs(dz) > 0.28 || stepDz != 0 && Math.abs(dx) > 0.28 || vx * stepDx + vz * stepDz < -0.01) {
                  turningCorner = true;
               }
            }

            boolean midAirFinal = path.size() == 1 && !player.isOnGround();
            double arrivalSq = midAirFinal ? 0.14 : (turningCorner ? 0.18 : 0.34);
            double distSq = dx * dx + dz * dz;
            if (!(distSq <= arrivalSq) && (walkStepTicks <= 8 || !(distSq <= 0.42) || !player.isOnGround())) {
               walkStepTicks++;
               cancelMining(client);
               gazeAlongPath(player, world);
               steerTo(client, player, next.getX() + 0.5, next.getZ() + 0.5, true);
               return;
            }

            path.pollFirst();
            walkStepTicks = 0;
            lastWalkStep = null;
            if (path.isEmpty()) {
               releaseMovementKeys(client);
               return;
            }

            next = path.peekFirst();
         }

         boolean steppingDownLip = feet.getX() == next.getX() && feet.getZ() == next.getZ() && feet.getY() > next.getY() && feet.getY() <= next.getY() + 3;
         int manhattanHoriz = Math.abs(next.getX() - feet.getX()) + Math.abs(next.getZ() - feet.getZ());
         int dy = next.getY() - feet.getY();
         if (!steppingDownLip) {
            boolean midAirLanding = !player.isOnGround()
               && feet.getSquaredDistance(next) <= 10.0
               && dy >= -3
               && dy <= 1
               && isSafeStandPos(world, next, config)
               && isPassable(world, next, world.getBlockState(next))
               && isPassable(world, next.up(), world.getBlockState(next.up()));
            if (midAirLanding && (manhattanHoriz != 1 || !canStepBetween(world, feet, next, config))) {
               cancelMining(client);
               gazeAlongPath(player, world);
               steerTo(client, player, next.getX() + 0.5, next.getZ() + 0.5, true);
            } else if (manhattanHoriz == 1 && dy >= -3 && dy <= 1 && canStepBetween(world, feet, next, config)) {
               BlockPos blockToMine = findNextStepBlockToClear(world, feet, next);
               if (blockToMine == null && isPileFalling(world, next) && !isPileFalling(world, feet)) {
                  cancelMining(client);
                  releaseMovementKeys(client);
                  gazeAlongPath(player, world);
               } else if (blockToMine == null) {
                  cornerRecenterTicks = 0;
                  cornerRecenterBlock = null;
                  if (!next.equals(lastWalkStep)) {
                     lastWalkStep = next;
                     walkStepTicks = 0;
                  }

                  walkStepTicks++;
                  if (walkStepTicks > 30) {
                     markTempBlocked(next, 60L);
                     path.clear();
                     releaseMovementKeys(client);
                  } else {
                     BlockPos next2 = peekSecondStep();
                     boolean straightNext2 = next2 != null
                        && next2.getX() - next.getX() == next.getX() - feet.getX()
                        && next2.getZ() - next.getZ() == next.getZ() - feet.getZ();
                     BlockPos aheadMine = null;
                     boolean instantTurn = next2 != null
                        && !straightNext2
                        && dy == 0
                        && next2.getY() == next.getY()
                        && player.isOnGround()
                        && Pickaxe.level() >= 10
                        && canStepBetween(world, next, next2, config);
                     if (instantTurn || straightNext2 && (dy == 0 || player.isOnGround() && next2.getY() - next.getY() == dy)) {
                        BlockPos cand = findNextStepBlockToClear(world, next, next2);
                        if (cand != null
                           && (dy <= 0 || !cand.equals(next.down()))
                           && isSafeToBreak(world, cand, config)
                           && player.getEyePos().squaredDistanceTo(Vec3d.ofCenter(cand)) <= 14.822500000000002) {
                           VisibleAim vis = findVisibleAimPoint(world, player, player.getEyePos(), cand);
                           if (vis != null) {
                              aheadMine = cand;
                              boolean isOre = config.isTargetOreBlock(world.getBlockState(cand).getBlock());
                              mineBlock(client, player, world, cand, vis.aimPoint, config, isOre, new BlockPos[]{next, next2}, 2);
                           }
                        }
                     }

                     if (aheadMine == null) {
                        cancelMining(client);
                        gazeAlongPath(player, world);
                     }

                     double horizDistToNext = Math.hypot(next.getX() + 0.5 - player.getX(), next.getZ() + 0.5 - player.getZ());
                     float stepYawErr = Math.abs(
                        MathHelper.wrapDegrees(
                           (float)(Math.toDegrees(Math.atan2(next.getZ() + 0.5 - player.getZ(), next.getX() + 0.5 - player.getX())) - 90.0) - player.getYaw()
                        )
                     );
                     steerTo(client, player, next.getX() + 0.5, next.getZ() + 0.5, !straightNext2);
                     boolean next2Clear = straightNext2
                        && next2.getY() == next.getY()
                        && isOpenSoon(world, next2, config)
                        && isOpenSoon(world, next2.up(), config);
                     boolean canSprintPath = config.autoSprint
                        && dy == 0
                        && next2Clear
                        && stepYawErr < 22.0F
                        && player.getHungerManager().getFoodLevel() > 6
                        && !player.horizontalCollision;
                     client.options.sprintKey.setPressed(canSprintPath);
                     client.options
                        .jumpKey
                        .setPressed(dy > 0 && (player.isOnGround() || player.isTouchingWater()) && (horizDistToNext <= 1.28 || player.horizontalCollision));
                  }
               } else if (!isSafeToBreak(world, blockToMine, config)) {
                  path.clear();
                  cancelMining(client);
                  releaseMovementKeys(client);
               } else {
                  if (!blockToMine.equals(cornerRecenterBlock)) {
                     cornerRecenterBlock = blockToMine.toImmutable();
                     cornerRecenterTicks = 0;
                  }

                  VisibleAim vis = findVisibleAimPoint(world, player, player.getEyePos(), blockToMine);
                  if (vis == null) {
                     double dxx = feet.getX() + 0.5 - player.getX();
                     double dzx = feet.getZ() + 0.5 - player.getZ();
                     double dSqCenter = dxx * dxx + dzx * dzx;
                     if (cornerRecenterTicks < 6 && dSqCenter > 0.09 && isSafeFloor(world, feet.down(), config)) {
                        cornerRecenterTicks++;
                        walkStepTicks++;
                        cancelMining(client);
                        aimActive = false;
                        steerTo(client, player, feet.getX() + 0.5, feet.getZ() + 0.5, true);
                        return;
                     }

                     BlockPos cornerBlocker = findFirstBlocker(world, player, player.getEyePos(), Vec3d.ofCenter(blockToMine), blockToMine);
                     if (cornerBlocker != null
                        && cornerBlocker.getY() >= feet.getY()
                        && !cornerBlocker.equals(feet.down())
                        && (dy <= 0 || !cornerBlocker.equals(next.down()))
                        && isSafeToBreak(world, cornerBlocker, config)
                        && player.getEyePos().squaredDistanceTo(Vec3d.ofCenter(cornerBlocker)) <= 18.0625) {
                        releaseMovementKeys(client);
                        VisibleAim cVis = findVisibleAimPoint(world, player, player.getEyePos(), cornerBlocker);
                        boolean cOre = config.isTargetOreBlock(world.getBlockState(cornerBlocker).getBlock());
                        mineBlock(client, player, world, cornerBlocker, cVis != null ? cVis.aimPoint : Vec3d.ofCenter(cornerBlocker), config, cOre, null, 0);
                        return;
                     }
                  } else {
                     cornerRecenterTicks = 0;
                  }

                  boolean walkCloserWhileMining = dy == 0 && vis != null && blockToMine.getX() == next.getX() && blockToMine.getZ() == next.getZ();
                  if (walkCloserWhileMining) {
                     double distToNext = Math.hypot(next.getX() + 0.5 - player.getX(), next.getZ() + 0.5 - player.getZ());
                     if ((distToNext > 0.86 || Pickaxe.isInstant(world, blockToMine)) && !player.horizontalCollision) {
                        steerTo(client, player, next.getX() + 0.5, next.getZ() + 0.5, false);
                     } else {
                        releaseMovementKeys(client);
                     }
                  } else {
                     releaseMovementKeys(client);
                  }

                  boolean isOre = config.isTargetOreBlock(world.getBlockState(blockToMine).getBlock());
                  Vec3d aimPt = vis != null ? vis.aimPoint : Vec3d.ofCenter(blockToMine);
                  mineBlock(client, player, world, blockToMine, aimPt, config, isOre, dy == 0 ? new BlockPos[]{next} : null, dy == 0 ? 1 : 0);
               }
            } else {
               path.clear();
               cancelMining(client);
               releaseMovementKeys(client);
            }
         } else if (!isSafeStandPos(world, next, config)) {
            path.clear();
            cancelMining(client);
            releaseMovementKeys(client);
         } else {
            for (int clearY = feet.getY(); clearY >= next.getY(); clearY--) {
               BlockPos clearPos = new BlockPos(next.getX(), clearY, next.getZ());
               if (!isPassable(world, clearPos, world.getBlockState(clearPos))) {
                  if (!isSafeToBreak(world, clearPos, config)) {
                     path.clear();
                     cancelMining(client);
                     releaseMovementKeys(client);
                     return;
                  }

                  releaseMovementKeys(client);
                  VisibleAim visx = findVisibleAimPoint(world, player, player.getEyePos(), clearPos);
                  boolean isOre = config.isTargetOreBlock(world.getBlockState(clearPos).getBlock());
                  mineBlock(client, player, world, clearPos, visx != null ? visx.aimPoint : Vec3d.ofCenter(clearPos), config, isOre, null, 0);
                  return;
               }
            }

            if (!next.equals(lastWalkStep)) {
               lastWalkStep = next;
               walkStepTicks = 0;
            }

            walkStepTicks++;
            if (walkStepTicks > 34) {
               markTempBlocked(next, 60L);
               path.clear();
               releaseMovementKeys(client);
            } else {
               cancelMining(client);
               gazeAlongPath(player, world);
               steerTo(client, player, next.getX() + 0.5, next.getZ() + 0.5, true);
            }
         }
      }
   }

   /** Prosty odcinek po równym: ta sama technika co w tunelu, więc kamera nie skacze między górnym i dolnym blokiem. */
   private static boolean runStraight(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, BlockPos feet, AutoMinerConfig config) {
      if (path.contains(feet)) {
         while (!path.isEmpty() && !path.peekFirst().equals(feet)) {
            path.pollFirst();
         }

         if (path.size() > 1) {
            path.pollFirst();
         }
      }

      if (path.isEmpty() || path.peekFirst().equals(feet) || !player.isOnGround()) {
         return false;
      }

      Direction run = null;
      BlockPos prev = feet;
      int steps = 0;
      int blocks = 0;
      for (BlockPos step : path) {
         if (steps == 3) {
            break;
         }

         Direction d = null;
         for (Direction side : HORIZONTAL_DIRS) {
            d = prev.offset(side).equals(step) ? side : d;
         }

         if (d == null || run != null && d != run) {
            break;
         }

         if (!canStepBetween(world, prev, step, config)) {
            return false;
         }

         blocks += countBlocksToBreakForStep(world, prev, step);
         run = d;
         prev = step;
         steps++;
      }

      // Krótki wolny odcinek to zwykły spacer, tam lepiej patrzeć przed siebie.
      if (steps == 0 || steps < 3 && blocks == 0) {
         return false;
      }

      Direction tunnel = tunnelDir;
      State was = state;
      String what = detail;
      Deque<BlockPos> plan = new ArrayDeque<>(path);
      tunnelDir = run;
      tunnelReach = steps;
      straightRun = true;
      straightBlocked = false;
      try {
         tickFastStraightTunnel(client, player, world, feet, feet.offset(run), config);
      } finally {
         straightRun = false;
         tunnelDir = tunnel;
         tunnelReach = 3;
         state = was;
         detail = what;
      }

      if (path.isEmpty()) {
         path.addAll(plan);
      }

      return !straightBlocked;
   }

   private static BlockPos peekSecondStep() {
      if (path.size() < 2) {
         return null;
      } else {
         Iterator<BlockPos> it = path.iterator();
         it.next();
         return it.next();
      }
   }

   private static BlockPos findNextStepBlockToClear(World world, BlockPos feet, BlockPos next) {
      int dy = next.getY() - feet.getY();
      List<BlockPos> order = new ArrayList<>(5);
      if (dy > 0) {
         order.add(feet.up(2));
         order.add(next.up());
         order.add(next);
      } else if (dy < 0) {
         for (int y = feet.getY() + 1; y >= next.getY(); y--) {
            order.add(new BlockPos(next.getX(), y, next.getZ()));
         }
      } else {
         order.add(next.up());
         order.add(next);
      }

      for (BlockPos pos : order) {
         if (!isPassable(world, pos, world.getBlockState(pos))) {
            return pos;
         }
      }

      return null;
   }

   private static boolean mineBlock(
      MinecraftClient client,
      ClientPlayerEntity player,
      ClientWorld world,
      BlockPos pos,
      Vec3d aimPoint,
      AutoMinerConfig config,
      boolean isOre,
      BlockPos[] allowedTunnelCols,
      int allowedTunnelCount
   ) {
      return mineBlock(client, player, world, pos, aimPoint, config, isOre, allowedTunnelCols, allowedTunnelCount, false);
   }

   private static boolean mineBlock(
      MinecraftClient client,
      ClientPlayerEntity player,
      ClientWorld world,
      BlockPos pos,
      Vec3d aimPoint,
      AutoMinerConfig config,
      boolean isOre,
      BlockPos[] allowedTunnelCols,
      int allowedTunnelCount,
      boolean steadyAim
   ) {
      BlockHitResult steadyHit = null;
      if (steadyAim) {
         if (!(aimedAt(client, player) instanceof BlockHitResult bhr)
            || bhr.getType() != Type.BLOCK) {
            client.options.attackKey.setPressed(false);
            if (client.currentScreen != null && client.interactionManager != null && client.interactionManager.isBreakingBlock()) {
               client.interactionManager.cancelBlockBreaking();
            }

            return false;
         }

         BlockPos hitPos = bhr.getBlockPos();
         BlockState hitState = world.getBlockState(hitPos);
         boolean hitOutlineSoft = isOutlineOnlySoftBlock(world, hitPos, hitState);
         boolean hitAllowed = isInAllowedTunnelCols(hitPos, allowedTunnelCols, allowedTunnelCount)
            || hitOutlineSoft && player.getEyePos().squaredDistanceTo(Vec3d.ofCenter(hitPos)) <= 18.0625;
         if (!hitAllowed
            || !isSafeToBreak(world, hitPos, config)
            || hitState.isAir()
            || !hitState.getFluidState().isEmpty()
            || isDangerousBlock(hitState)
            || !hitOutlineSoft && isPassable(world, hitPos, hitState)) {
            client.options.attackKey.setPressed(false);
            if (client.currentScreen != null && client.interactionManager != null && client.interactionManager.isBreakingBlock()) {
               client.interactionManager.cancelBlockBreaking();
            }

            return false;
         }

         steadyHit = bhr;
         pos = hitPos;
         isOre = config.isTargetOreBlock(hitState.getBlock());
      }

      BlockState state = world.getBlockState(pos);
      boolean posOutlineSoft = isOutlineOnlySoftBlock(world, pos, state);
      if (state.isAir() || !posOutlineSoft && isPassable(world, pos, state)) {
         onBlockBroken(world, player, pos, config, isOre, miningOreType, miningWasFalling, miningWasOutlineSoft, countNonJunkInventoryItems(player, config));
         miningPos = null;
         miningWasOre = false;
         miningOreType = null;
         miningWasFalling = false;
         miningWasOutlineSoft = false;
         miningTicks = 0;
         miningHitTicks = 0;
         client.options.attackKey.setPressed(false);
         return false;
      } else if (!isSafeToBreak(world, pos, config)) {
         cancelMining(client);
         markTempBlocked(pos, 80L);
         return false;
      } else {
         if (!pos.equals(miningPos)) {
            miningPos = pos.toImmutable();
            miningWasOre = isOre;
            miningWasFalling = state.getBlock() instanceof FallingBlock;
            miningWasOutlineSoft = posOutlineSoft;
            miningTicks = 0;
            miningHitTicks = 0;
            miningMissTicks = 0;
            recenterAttemptsOnPos = 0;
         }

         miningTicks++;
         if (selectBestTool(client, player, state, isOre)) {
            toolSwitchPauseTicks = 1;
            client.options.attackKey.setPressed(false);
            return false;
         } else if (toolSwitchPauseTicks > 0) {
            client.options.attackKey.setPressed(false);
            return false;
         } else {
            float breakDelta = state.calcBlockBreakingDelta(player, world, pos);
            int expectedTicks = breakDelta > 1.0E-4F ? (int)Math.ceil(1.0F / breakDelta) : 60;
            int maxBreakTicks = MathHelper.clamp(expectedTicks * 2 + 25, 45, 360);
            if (miningTicks > maxBreakTicks) {
               boolean actuallyHeldAttack = miningHitTicks >= 20;
               cancelMining(client);
               markTempBlocked(pos, 160L);
               veinQueue.remove(pos);
               if (pos.equals(activeOreTarget)) {
                  activeOreTarget = null;
               }

               path.clear();
               if (actuallyHeldAttack && !posOutlineSoft) {
                  onProtectedOrUnbreakableHit(client);
               }

               return false;
            } else {
               if (!steadyAim && aimPoint != null) {
                  boolean instamine = breakDelta >= 0.999F;
                  boolean isFalling = state.getBlock() instanceof FallingBlock;
                  float resp = isFalling ? 12.0F : (instamine ? 28.0F : 19.0F);
                  float maxDegPerSec = isFalling ? 280.0F : (instamine ? 620.0F : 420.0F);
                  aimToward(player, miningTicks > 1 && miningHitTicks > 0 ? leadAimPoint(world, player, pos, aimPoint) : calmAimPoint(world, player, pos, aimPoint), resp, maxDegPerSec);
               }

               BlockHitResult bhr;
               if (steadyHit != null) {
                  bhr = steadyHit;
               } else {
                  if (!(aimedAt(client, player) instanceof BlockHitResult hit)
                     || hit.getType() != Type.BLOCK) {
                     client.options.attackKey.setPressed(false);
                     if (aimError(player) < 5.0F) {
                        miningMissTicks++;
                     }

                     handleCrosshairMiss(client, player, world, config, pos, isOre);
                     return false;
                  }

                  bhr = hit;
               }

               BlockPos hitPos = bhr.getBlockPos();
               BlockState hitState = world.getBlockState(hitPos);
               boolean hitOutlineSoft = isOutlineOnlySoftBlock(world, hitPos, hitState);
               boolean hitWanted = steadyAim
                  ? isInAllowedTunnelCols(hitPos, allowedTunnelCols, allowedTunnelCount) || hitOutlineSoft
                  : hitPos.equals(pos) || veinQueue.contains(hitPos) || isInAllowedTunnelCols(hitPos, allowedTunnelCols, allowedTunnelCount);
               if (!steadyAim && !hitWanted && hitOutlineSoft && isSafeToBreak(world, hitPos, config)) {
                  hitWanted = true;
               }

               if (!steadyAim
                  && !hitWanted
                  && miningMissTicks >= 3
                  && hitPos.getY() >= player.getBlockPos().getY()
                  && isSafeToBreak(world, hitPos, config)
                  && (
                     AutoMinerEngine.state == State.MINING_ORE
                        || AutoMinerEngine.state == State.COLLECTING
                        || pos.equals(stuckBreakTarget)
                        || player.getEyePos().squaredDistanceTo(Vec3d.ofCenter(hitPos)) < player.getEyePos().squaredDistanceTo(Vec3d.ofCenter(pos)) + 0.35
                  )) {
                  hitWanted = true;
               }

               if (hitWanted
                  && isSafeToBreak(world, hitPos, config)
                  && !hitState.isAir()
                  && hitState.getFluidState().isEmpty()
                  && !isDangerousBlock(hitState)
                  && (hitOutlineSoft || !isPassable(world, hitPos, hitState))) {
                  boolean hitIsOre = config.isTargetOreBlock(hitState.getBlock());
                  if (!hitPos.equals(pos) && !hitOutlineSoft && selectBestTool(client, player, hitState, hitIsOre)) {
                     toolSwitchPauseTicks = 1;
                     client.options.attackKey.setPressed(false);
                     return false;
                  } else {
                     miningMissTicks = 0;
                     miningHitTicks++;
                     miningPos = hitPos.toImmutable();
                     miningWasOre = hitIsOre;
                     miningOreType = hitIsOre ? OreType.fromBlock(hitState.getBlock()) : null;
                     miningWasFalling = hitState.getBlock() instanceof FallingBlock;
                     miningWasOutlineSoft = hitOutlineSoft;
                     mayBreak.clear();
                     mayBreak.add(pos.toImmutable());
                     mayBreak.add(hitPos.toImmutable());
                     for (int i = 0; i < allowedTunnelCount; i++) {
                        mayBreak.add(allowedTunnelCols[i].toImmutable());
                        mayBreak.add(allowedTunnelCols[i].up());
                     }

                     if (client.currentScreen == null && client.mouse.isCursorLocked()) {
                        // Tylko trzymanie przycisku, bez klikania w następny blok. Kliknięcie w przerwie między blokami
                        // serwer potrafi odrzucić, a wtedy blok wraca i trzeba go kopać drugi raz.
                        client.options.attackKey.setPressed(true);
                     } else if (client.interactionManager != null) {
                        client.options.attackKey.setPressed(false);
                        if (client.interactionManager.updateBlockBreakingProgress(hitPos, bhr.getSide())) {
                           player.swingHand(Hand.MAIN_HAND);
                        }
                     }

                     return true;
                  }
               } else {
                  client.options.attackKey.setPressed(false);
                  if (!steadyAim) {
                     if (aimError(player) < 5.0F) {
                        miningMissTicks++;
                     }

                     handleCrosshairMiss(client, player, world, config, pos, isOre);
                  }

                  return false;
               }
            }
         }
      }
   }

   private static void handleCrosshairMiss(
      MinecraftClient client, ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config, BlockPos pos, boolean isOre
   ) {
      if (miningMissTicks >= 9) {
         miningMissTicks = 0;
         BlockPos feet = player.getBlockPos();
         double dx = feet.getX() + 0.5 - player.getX();
         double dz = feet.getZ() + 0.5 - player.getZ();
         if (recenterAttemptsOnPos == 0 && dx * dx + dz * dz > 0.09 && isSafeFloor(world, feet.down(), config)) {
            recenterAttemptsOnPos++;
            recenterTicks = 4;
         } else {
            cancelMining(client);
            if (isOre) {
               postponeOre(pos);
            } else {
               markTempBlocked(pos, 40L);
            }

            veinQueue.remove(pos);
            if (pos.equals(activeOreTarget)) {
               activeOreTarget = null;
            }

            if (pos.equals(stuckBreakTarget)) {
               stuckBreakTarget = null;
            }

            path.clear();
         }
      }
   }

   private static boolean isInAllowedTunnelCols(BlockPos pos, BlockPos[] cols, int count) {
      if (cols != null && count > 0) {
         for (int i = 0; i < count; i++) {
            BlockPos col = cols[i];
            if (pos.equals(col) || pos.equals(col.up())) {
               return true;
            }
         }

         return false;
      } else {
         return false;
      }
   }

   private static void onProtectedOrUnbreakableHit(MinecraftClient client) {
      protectedHitsRecent++;
      lastProtectedHitTick = tickCounter;
      boolean claimBar = isNationClaimBossBarActive(client);
      if (protectedHitsRecent >= 2 || isSectorBossBarActive(client) || claimBar) {
         if (claimBar) {
            escapingNationClaim = true;
         }

         turnAwayFromBorder(client, claimBar ? "teren państwa (brak niszczenia)" : "nie można niszczyć (sektor/ochrona)");
      }
   }

   /**
    * Serwer nie uznał wykopania i blok wrócił. Bot odsuwa się o pół kroku i chwilę czeka. Wchodząc w ten blok,
    * byłby ciągle cofany, serwer odrzucałby kolejne próby i wyglądałoby to jak teren chroniony.
    */
   private static boolean waitForServer(MinecraftClient client, ClientPlayerEntity player, ClientWorld world) {
      if (tickCounter > returnedUntil + 12L) {
         returnedPos = null;
         for (Entry<BlockPos, Integer> tried : breakAttemptCount.entrySet()) {
            BlockPos p = tried.getKey();
            BlockState st = world.getBlockState(p);
            if (tried.getValue() > returnedSeen.getOrDefault(p, 0)
               && player.getEyePos().squaredDistanceTo(Vec3d.ofCenter(p)) < 9.0 && !isPassable(world, p, st) && !(st.getBlock() instanceof FallingBlock)) {
               returnedPos = p;
               returnedSeen.put(p, tried.getValue());
               returnedUntil = tickCounter + 5L;
               break;
            }
         }
      }

      if (returnedPos == null || tickCounter > returnedUntil) {
         return false;
      }

      BlockPos feet = player.getBlockPos();
      double x = feet.getX() + 0.5 - 0.15 * Integer.signum(returnedPos.getX() - feet.getX());
      double z = feet.getZ() + 0.5 - 0.15 * Integer.signum(returnedPos.getZ() - feet.getZ());
      cancelMining(client);
      steerTo(client, player, x, z, true);
      return true;
   }

   private static void onBlockBroken(
      ClientWorld world,
      ClientPlayerEntity player,
      BlockPos pos,
      AutoMinerConfig config,
      boolean isOre,
      OreType brokenOreType,
      boolean wasFalling,
      boolean wasOutlineSoft,
      int curNonJunkCount
   ) {
      BlockPos immutable = pos.toImmutable();
      boolean above = world.getBlockState(immutable.up()).getBlock() instanceof FallingBlock;
      boolean gravityPile = wasFalling || above;
      // Reszta słupa może być jeszcze w powietrzu, więc po wykopaniu spadłego bloku też chwilę czeka.
      boolean sameCol = fallingPileCol != null
         && fallingPileCol.getX() == immutable.getX()
         && fallingPileCol.getZ() == immutable.getZ()
         && tickCounter - fallingPileHoldUntilTick < 40L;
      if (player != null && (above || wasFalling && sameCol)) {
         fallingPileCol = new BlockPos(immutable.getX(), player.getBlockPos().getY(), immutable.getZ());
         fallingPileHoldUntilTick = tickCounter + 10L;
      }

      int attempts = 1;
      if (!gravityPile && !wasOutlineSoft) {
         attempts = breakAttemptCount.getOrDefault(immutable, 0) + 1;
         breakAttemptCount.put(immutable, attempts);
         breakAttemptExpiry.put(immutable, tickCounter + 90L);
         MinecraftClient mc = MinecraftClient.getInstance();
         int cancelLimit = mc != null && isSectorBossBarActive(mc) ? 3 : 4;
         if (attempts >= cancelLimit) {
            markTempBlocked(immutable, 180L);
            if (mc != null) {
               onProtectedOrUnbreakableHit(mc);
            }

            return;
         }
      }

      if (miningHitTicks > 1) {
         lastBreakTick = tickCounter;
      }

      antiXrayWatch.put(immutable, tickCounter + 22L);
      tempBlocked.keySet().removeIf(p -> p.getSquaredDistance(immutable) <= 12.0);
      if (attempts <= 1) {
         anchorX = Double.NaN;
         anchorY = Double.NaN;
         anchorZ = Double.NaN;
         stuckRecoveryStage = 0;
         noBreakMiningTicks = 0;
      }

      if (immutable.equals(activeOreTarget)) {
         activeOreTarget = null;
      }

      if (isOre) {
         recordBrokenOreForDrops(player, immutable, brokenOreType, config, curNonJunkCount);
      }

      for (Direction d : Direction.values()) {
         if (d != Direction.DOWN && !world.getBlockState(immutable.offset(d)).getFluidState().isEmpty()) {
            plugPos = immutable;
            plugFrom = tickCounter + 5L + dropWaitTicks(player);
            plugUntil = tickCounter + 90L;
         }
      }

      scanNeighborsAfterBreak(world, immutable, config);
   }

   /** Przedmiot pojawia się dopiero po odpowiedzi serwera, więc przy dużym pingu trzeba czekać dłużej. */
   private static int dropWaitTicks(ClientPlayerEntity player) {
      ClientPlayNetworkHandler net = MinecraftClient.getInstance().getNetworkHandler();
      PlayerListEntry self = net == null || player == null ? null : net.getPlayerListEntry(player.getUuid());
      return MathHelper.clamp(5 + (self == null ? 0 : self.getLatency()) / 40, 5, 20);
   }

   private static void recordBrokenOreForDrops(
      ClientPlayerEntity player, BlockPos brokenPos, OreType brokenOreType, AutoMinerConfig config, int curNonJunkCount
   ) {
      BlockPos immutable = brokenPos.toImmutable();
      oresMinedSession++;
      if (brokenOreType != null && (config == null || config.isOreSelected(brokenOreType))) {
         sessionOreBlocks.merge(brokenOreType, 1, Integer::sum);
      }

      lastMinedOre = immutable;
      veinQueue.remove(immutable);
      recentMinedOres.put(immutable, tickCounter + 200L);
      pendingDropZones.put(immutable, tickCounter + 1200L);
      pendingDropZoneBornTick.put(immutable, tickCounter);
      boolean alreadyReceived = prevTickNonJunkCount >= 0 && curNonJunkCount > prevTickNonJunkCount;
      if (!alreadyReceived && config.collectOreDrops && hasAnyRoomForDrops(player, config)) {
         dropSpawnWaitBaseline = prevTickNonJunkCount >= 0 ? prevTickNonJunkCount : curNonJunkCount;
         dropSpawnWaitPos = immutable;
         dropSpawnWaitTicks = dropWaitTicks(player);
         if (MinecraftClient.getInstance().world != null) {
            noteDropNear(player, MinecraftClient.getInstance().world, config);
         }
      }

      if (veinQueue.isEmpty()) {
         antiXrayHoldTicks = Math.max(antiXrayHoldTicks, 2);
      }
   }

   /** Plan dla gracza, np. „Diamenty 4, potem Złoto 3”. */
   private static String orePlan(World world, AutoMinerConfig config, Block now) {
      Map<String, Integer> kinds = new java.util.LinkedHashMap<>();
      String first = config.targetBlockLabel(now);
      kinds.put(first, 0);
      for (BlockPos ore : veinQueue) {
         kinds.merge(config.targetBlockLabel(world.getBlockState(ore).getBlock()), 1, Integer::sum);
      }

      StringBuilder out = new StringBuilder(first + " " + kinds.remove(first));
      String join = ", potem ";
      for (Entry<String, Integer> e : kinds.entrySet()) {
         out.append(join).append(e.getKey()).append(' ').append(e.getValue());
         join = ", ";
      }

      return out.toString();
   }

   /** Nie wyszło. Bot spróbuje jeszcze dwa razy z innego miejsca, a dopiero potem odpuści. */
   private static void postponeOre(BlockPos ore) {
      int fails = oreFails.merge(ore, 1, Integer::sum);
      markTempBlocked(ore, fails < 3 ? 30L : 1200L);
      veinQueue.remove(ore);
   }

   /** Przypomina sobie rudy, które już widział, a które wypadły z zasięgu szukania. */
   private static void recallOres(ClientWorld world, BlockPos from, AutoMinerConfig config) {
      for (BlockPos ore : veinQueue) {
         oreMemory.put(ore, tickCounter + 1200L);
      }

      Iterator<Entry<BlockPos, Long>> it = oreMemory.entrySet().iterator();
      while (it.hasNext()) {
         Entry<BlockPos, Long> e = it.next();
         BlockPos ore = e.getKey();
         if (e.getValue() < tickCounter || !config.isTargetOreBlock(world.getBlockState(ore).getBlock())) {
            it.remove();
         } else if (veinQueue.size() < 96
            && ore.getSquaredDistance(from) <= Math.pow(Pickaxe.range(config) + 5.0, 2.0)
            && !veinQueue.contains(ore)
            && !isTempBlocked(ore)
            && !isBeyondBorder(ore)
            && isSafeToBreak(world, ore, config)) {
            veinQueue.add(ore);
         }
      }
   }

   /** Czy tę rudę można kopać od razu, bez robienia kroku. */
   private static boolean isOreInReach(World world, ClientPlayerEntity player, Vec3d eye, BlockPos ore) {
      return eye.squaredDistanceTo(Vec3d.ofCenter(ore)) <= 18.0625 && findVisibleAimPoint(world, player, eye, ore) != null;
   }

   /**
    * Ruda, do której jest najbliżej: najpierw ta w zasięgu ręki, potem ta z najkrótszą drogą razem
    * z kopaniem. Obecny cel zmienia się tylko na wyraźnie bliższy, żeby bot nie biegał w kółko.
    */
   private static BlockPos pickBestOreTarget(World world, ClientPlayerEntity player, Vec3d eye, BlockPos current) {
      BlockPos best = null;
      double bestScore = Double.MAX_VALUE;
      Vec3d look = player.getRotationVec(1.0F);
      if (current == null && leadTo != null && veinQueue.contains(leadTo) && isOreInReach(world, player, eye, leadTo)) {
         // Kamera już do niej jedzie, więc plan się nie zmienia.
         return leadTo;
      }

      if (current != null && path.size() <= 3 && isPathValidForTarget(world, player.getBlockPos(), path, current, AutoMinerClient.getConfig())) {
         // Już prawie doszedł, więc nie zmienia zdania.
         return current;
      }

      for (BlockPos pos : veinQueue) {
         if (isOreInReach(world, player, eye, pos)) {
            if (pos.equals(current)) {
               return current;
            }

            Vec3d toOre = Vec3d.ofCenter(pos).subtract(eye);
            double dist = toOre.length();
            double turn = dist > 0.05 ? Math.acos(MathHelper.clamp(look.dotProduct(toOre) / dist, -1.0, 1.0)) : 0.0;
            double score = dist * 0.6 + turn * 1.2;
            if (score < bestScore) {
               bestScore = score;
               best = pos;
            }
         }
      }

      if (best != null) {
         return best;
      }

      Map<BlockPos, Double> costs = oreWalkCosts(world, player.getBlockPos());
      for (Entry<BlockPos, Double> e : costs.entrySet()) {
         e.setValue(e.getValue() + orePlanBias(player.getBlockPos(), e.getKey()));
         if (e.getValue() < bestScore) {
            bestScore = e.getValue();
            best = e.getKey();
         }
      }

      if (best == null) {
         if (current != null) {
            return current;
         }

         for (BlockPos pos : veinQueue) {
            double dist = eye.squaredDistanceTo(Vec3d.ofCenter(pos));
            if (dist < bestScore) {
               bestScore = dist;
               best = pos;
            }
         }

         return best;
      }

      return current != null && costs.getOrDefault(current, Double.MAX_VALUE) <= bestScore + 1.5 ? current : best;
   }

   /** Przy podobnej odległości: najpierw dokończyć zaczętą żyłę, potem to, co zostałoby z tyłu. */
   private static double orePlanBias(BlockPos from, BlockPos ore) {
      double bias = MathHelper.clamp(forwardProgress(from, ore, tunnelDir), -5, 5) * 0.12;
      if (lastMinedOre != null && lastMinedOre.getSquaredDistance(ore) <= 6.0) {
         bias -= 0.8;
      }

      return bias;
   }

   /** Jedno przeszukanie od gracza liczy koszt dojścia do wszystkich znanych rud w pobliżu. */
   private static Map<BlockPos, Double> oreWalkCosts(World world, BlockPos start) {
      AutoMinerConfig config = AutoMinerClient.getConfig();
      Map<BlockPos, Double> costs = new HashMap<>();
      int anchor = Math.abs(start.getY() - baseY) <= 4 ? baseY : start.getY();
      int minY = Math.min(anchor - 5, start.getY());
      int maxY = Math.max(anchor + 6, start.getY());
      PriorityQueue<AStarNode> open = new PriorityQueue<>(Comparator.comparingDouble(AStarNode::f));
      Map<BlockPos, Double> gScore = new HashMap<>();
      open.add(new AStarNode(start, 0.0, 0.0));
      gScore.put(start, 0.0);
      double bestCost = Double.MAX_VALUE;
      int visited = 0;

      while (!open.isEmpty() && visited < 1200) {
         AStarNode node = open.poll();
         BlockPos cur = node.pos;
         if (node.g > gScore.getOrDefault(cur, Double.MAX_VALUE) + 1.0E-6) {
            continue;
         }

         // Zapas 4: potrzebny jest też koszt obecnego celu, a nie tylko najbliższej rudy.
         if (node.g > bestCost + 4.0 || node.g >= 60.0) {
            break;
         }

         visited++;
         for (BlockPos ore : veinQueue) {
            double dx = cur.getX() - ore.getX();
            double dy = cur.getY() + 1.12 - ore.getY();
            double dz = cur.getZ() - ore.getZ();
            double distSq = dx * dx + dy * dy + dz * dz;
            if (distSq <= 13.69) {
               double cost = node.g + Math.sqrt(distSq) * 0.8;
               if (cost < costs.getOrDefault(ore, Double.MAX_VALUE)) {
                  costs.put(ore, cost);
                  bestCost = Math.min(bestCost, cost);
               }
            }
         }

         for (Direction dir : HORIZONTAL_DIRS) {
            for (int dy = 1; dy >= -3; dy--) {
               BlockPos next = cur.offset(dir).up(dy);
               if (next.getY() >= minY && next.getY() <= maxY && canStepBetween(world, cur, next, config)) {
                  double g = node.g + 0.65 + breakCostForStep(world, cur, next) + (dy != 0 ? 0.25 : 0.0);
                  if (g < gScore.getOrDefault(next, Double.MAX_VALUE)) {
                     gScore.put(next, g);
                     open.add(new AStarNode(next, g, g));
                  }
               }
            }
         }
      }

      return costs;
   }

   private static void scanNeighborsAfterBreak(ClientWorld world, BlockPos brokenPos, AutoMinerConfig config) {
      for (int dx = -1; dx <= 1; dx++) {
         for (int dy = -1; dy <= 1; dy++) {
            for (int dz = -1; dz <= 1; dz++) {
               BlockPos n = brokenPos.add(dx, dy, dz);
               if (!veinQueue.contains(n) && !isTempBlocked(n) && config.isTargetOreBlock(world.getBlockState(n).getBlock()) && isSafeToBreak(world, n, config)
                  )
                {
                  floodFillVein(world, n.toImmutable(), config);
               }
            }
         }
      }
   }

   private static VisibleAim findVisibleAimPoint(World world, ClientPlayerEntity player, Vec3d eye, BlockPos targetPos) {
      if (targetPos.equals(lastStableAimBlock) && lastStableAimPoint != null && eye.squaredDistanceTo(lastStableAimPoint) <= 18.0625) {
         BlockHitResult cachedHit = world.raycast(new RaycastContext(eye, lastStableAimPoint, ShapeType.OUTLINE, FluidHandling.ANY, player));
         if (cachedHit.getType() == Type.BLOCK && cachedHit.getBlockPos().equals(targetPos)) {
            return new VisibleAim(lastStableAimPoint, cachedHit.getSide());
         }
      }

      Vec3d center = Vec3d.ofCenter(targetPos);
      List<Vec3d> candidates = new ArrayList<>(14);
      VoxelShape outline = world.getBlockState(targetPos).getOutlineShape(world, targetPos);
      if (!outline.isEmpty()) {
         Vec3d shapeCenter = outline.getBoundingBox().getCenter().add(targetPos.getX(), targetPos.getY(), targetPos.getZ());
         candidates.add(shapeCenter);
      }

      candidates.add(center);
      candidates.add(center.add(0.0, 0.44, 0.0));
      candidates.add(center.add(0.0, -0.44, 0.0));
      candidates.add(center.add(0.44, 0.0, 0.0));
      candidates.add(center.add(-0.44, 0.0, 0.0));
      candidates.add(center.add(0.0, 0.0, 0.44));
      candidates.add(center.add(0.0, 0.0, -0.44));
      candidates.add(center.add(0.0, 0.28, 0.0));
      candidates.add(center.add(0.0, -0.28, 0.0));
      candidates.add(center.add(0.28, 0.0, 0.0));
      candidates.add(center.add(-0.28, 0.0, 0.0));
      candidates.add(center.add(0.0, 0.0, 0.28));
      candidates.add(center.add(0.0, 0.0, -0.28));

      for (Vec3d pt : candidates) {
         if (!(eye.squaredDistanceTo(pt) > 18.0625)) {
            BlockHitResult hit = world.raycast(new RaycastContext(eye, pt, ShapeType.OUTLINE, FluidHandling.ANY, player));
            if (hit.getType() == Type.BLOCK && hit.getBlockPos().equals(targetPos)) {
               lastStableAimBlock = targetPos.toImmutable();
               lastStableAimPoint = pt;
               return new VisibleAim(pt, hit.getSide());
            }
         }
      }

      for (Vec3d ptx : candidates) {
         if (!(eye.squaredDistanceTo(ptx) > 18.0625)) {
            BlockHitResult hit = world.raycast(new RaycastContext(eye, ptx, ShapeType.COLLIDER, FluidHandling.ANY, player));
            if (hit.getType() == Type.BLOCK && hit.getBlockPos().equals(targetPos)) {
               lastStableAimBlock = targetPos.toImmutable();
               lastStableAimPoint = ptx;
               return new VisibleAim(ptx, hit.getSide());
            }
         }
      }

      return null;
   }

   private static BlockPos findFirstBlocker(World world, ClientPlayerEntity player, Vec3d eye, Vec3d targetCenter, BlockPos targetPos) {
      BlockHitResult hit = world.raycast(new RaycastContext(eye, targetCenter, ShapeType.COLLIDER, FluidHandling.ANY, player));
      if (hit.getType() == Type.MISS) {
         return null;
      } else {
         BlockPos hitPos = hit.getBlockPos();
         return hitPos.equals(targetPos) ? null : hitPos.toImmutable();
      }
   }

   private static List<BlockPos> findSafePathToOre(World world, BlockPos start, BlockPos orePos, AutoMinerConfig config, boolean requireClose) {
      int anchorY = Math.abs(start.getY() - baseY) <= 4 ? baseY : start.getY();
      int targetY = orePos.getY() >= anchorY + 3
         ? Math.min(orePos.getY() - 1, anchorY + 6)
         : (orePos.getY() <= anchorY - 2 ? Math.max(orePos.getY(), anchorY - 5) : anchorY);
      int minY = Math.min(Math.min(anchorY, targetY), start.getY());
      int maxY = Math.max(Math.max(anchorY, targetY), start.getY());
      PriorityQueue<AStarNode> open = new PriorityQueue<>(Comparator.comparingDouble(AStarNode::f));
      Map<BlockPos, BlockPos> parent = new HashMap<>();
      Map<BlockPos, Double> gScore = new HashMap<>();
      open.add(new AStarNode(start, 0.0, oreHeuristic(start, orePos, targetY)));
      parent.put(start, null);
      gScore.put(start, 0.0);
      BlockPos bestGoal = null;
      double bestGoalScore = Double.MAX_VALUE;
      Vec3d oreCenter = Vec3d.ofCenter(orePos);
      double maxHorizSq = requireClose ? 3.0625 : 13.690000000000001;
      int visited = 0;

      while (!open.isEmpty() && visited < 1200) {
         AStarNode node = open.poll();
         BlockPos cur = node.pos;
         if (!(node.g > gScore.getOrDefault(cur, Double.MAX_VALUE) + 1.0E-6)) {
            visited++;
            if (!cur.equals(start) && !cur.equals(orePos.up())) {
               Vec3d standEye = new Vec3d(cur.getX() + 0.5, cur.getY() + 1.62, cur.getZ() + 0.5);
               double distSq = standEye.squaredDistanceTo(oreCenter);
               double dx = cur.getX() + 0.5 - oreCenter.x;
               double dz = cur.getZ() + 0.5 - oreCenter.z;
               double hSq = dx * dx + dz * dz;
               boolean vertOk = !requireClose || orePos.getY() >= cur.getY() - 1 && orePos.getY() <= cur.getY() + 2;
               boolean inRange = requireClose ? hSq <= maxHorizSq && distSq <= 18.0625 && vertOk : distSq <= 13.690000000000001;
               if (inRange && (cur.getY() == anchorY || canReturnToY(world, cur, anchorY, config))) {
                  double score = node.g + hSq * 0.9;
                  if (score < bestGoalScore) {
                     bestGoalScore = score;
                     bestGoal = cur;
                     if (hSq <= 1.15 && Math.abs(cur.getY() - targetY) <= 1) {
                        break;
                     }
                  }
               }
            }

            if (!(node.g >= 60.0)) {
               int prefDy = Integer.compare(targetY, cur.getY());
               int[] dyOrder = minY == maxY
                  ? new int[]{0}
                  : (prefDy > 0 ? new int[]{1, 0, -1, -2, -3} : (prefDy < 0 ? new int[]{-1, -2, -3, 0, 1} : new int[]{0, -1, -2, -3, 1}));

               for (Direction dir : HORIZONTAL_DIRS) {
                  for (int dy : dyOrder) {
                     BlockPos next = cur.offset(dir).up(dy);
                     if (next.getY() >= minY && next.getY() <= maxY && canStepBetween(world, cur, next, config)) {
                        double stepCost = 0.65 + breakCostForStep(world, cur, next) + (dy != 0 ? 0.25 : 0.0) + turnCost(parent, cur, dir);
                        double tentativeG = node.g + stepCost;
                        if (tentativeG < gScore.getOrDefault(next, Double.MAX_VALUE)) {
                           gScore.put(next, tentativeG);
                           parent.put(next, cur);
                           open.add(new AStarNode(next, tentativeG, tentativeG + oreHeuristic(next, orePos, targetY) * 1.5));
                        }
                     }
                  }
               }
            }
         }
      }

      return bestGoal == null ? null : reconstructPath(parent, bestGoal);
   }

   private static double oreHeuristic(BlockPos pos, BlockPos orePos, int targetY) {
      return (Math.abs(pos.getX() - orePos.getX()) + Math.abs(pos.getZ() - orePos.getZ())) * 0.85 + Math.abs(pos.getY() - targetY) * 1.15;
   }

   /** Czas kopania na tym kroku, w tej samej mierze co chodzenie. */
   private static double breakCostForStep(World world, BlockPos feet, BlockPos next) {
      double cost = 0.0;
      if (next.getY() > feet.getY() && !isPassable(world, feet.up(2), world.getBlockState(feet.up(2)))) {
         cost += Pickaxe.cost(world, feet.up(2));
      }

      int top = Math.max(next.getY() + 1, feet.getY() + 1);
      for (int y = top; y >= next.getY(); y--) {
         BlockPos p = new BlockPos(next.getX(), y, next.getZ());
         if (!isPassable(world, p, world.getBlockState(p))) {
            cost += Pickaxe.cost(world, p);
         }
      }

      // Jeśli po wykopaniu coś spadnie z góry, to też trzeba będzie odkopać.
      return cost + Pickaxe.cost(collapseTicks(world, new BlockPos(next.getX(), top, next.getZ())));
   }

   static int countBlocksToBreakForStep(World world, BlockPos feet, BlockPos next) {
      int count = 0;
      int dy = next.getY() - feet.getY();
      if (dy > 0 && !isPassable(world, feet.up(2), world.getBlockState(feet.up(2)))) {
         count++;
      }

      if (dy < 0) {
         for (int y = feet.getY() + 1; y >= next.getY(); y--) {
            BlockPos p = new BlockPos(next.getX(), y, next.getZ());
            if (!isPassable(world, p, world.getBlockState(p))) {
               count++;
            }
         }

         return count;
      } else {
         if (!isPassable(world, next.up(), world.getBlockState(next.up()))) {
            count++;
         }

         if (!isPassable(world, next, world.getBlockState(next))) {
            count++;
         }

         return count;
      }
   }

   private static List<BlockPos> findSafePathToDrop(World world, BlockPos start, ItemEntity drop, AutoMinerConfig config, boolean requireExact) {
      int refY = Math.abs(start.getY() - baseY) <= 4 ? baseY : start.getY();
      BlockPos dropBlock = drop.getBlockPos();
      int minY = Math.max(world.getBottomY() + 2, Math.min(refY, start.getY()) - 7);
      int maxY = Math.min(world.getTopYInclusive() - 2, Math.max(refY, start.getY()) + 4);
      int preferredTargetY = dropBlock.getY();
      if (dropBlock.getY() == refY + 1 && isSafeStandPos(world, dropBlock.down(), config)) {
         preferredTargetY = refY;
      }

      int goalY = MathHelper.clamp(preferredTargetY, minY, maxY);
      PriorityQueue<AStarNode> open = new PriorityQueue<>(Comparator.comparingDouble(AStarNode::f));
      Map<BlockPos, BlockPos> parent = new HashMap<>();
      Map<BlockPos, Double> gScore = new HashMap<>();
      open.add(new AStarNode(start, 0.0, oreHeuristic(start, dropBlock, goalY)));
      parent.put(start, null);
      gScore.put(start, 0.0);
      BlockPos bestGoal = null;
      double bestScore = Double.MAX_VALUE;
      int visited = 0;

      while (!open.isEmpty() && visited < 720) {
         AStarNode node = open.poll();
         BlockPos cur = node.pos;
         if (!(node.g > gScore.getOrDefault(cur, Double.MAX_VALUE) + 1.0E-6)) {
            visited++;
            if (!cur.equals(start)) {
               double dx = cur.getX() + 0.5 - drop.getX();
               double dz = cur.getZ() + 0.5 - drop.getZ();
               double dy = drop.getY() - cur.getY();
               boolean exactBlock = isExactDropGoal(cur, drop);
               boolean inPickupReach = requireExact ? exactBlock : Math.abs(dx) <= 1.15 && Math.abs(dz) <= 1.15 && dy >= -0.5 && dy <= 2.05;
               if (inPickupReach && (cur.getY() == refY || canReturnToY(world, cur, refY, config))) {
                  double hSq = dx * dx + dz * dz;
                  double score = node.g + hSq * 1.6 + Math.abs(cur.getY() - refY) * 0.5 - (exactBlock ? 1.8 : 0.0);
                  if (score < bestScore) {
                     bestScore = score;
                     bestGoal = cur;
                     if (exactBlock && node.g <= 3.0) {
                        break;
                     }
                  }
               }
            }

            if (!(node.g >= 32.0) && cur.getManhattanDistance(start) < 18) {
               int preferredDy = Integer.compare(goalY, cur.getY());
               int[] dyOrder = preferredDy < 0 ? new int[]{-1, -2, -3, 0, 1} : (preferredDy > 0 ? new int[]{1, 0, -1, -2, -3} : new int[]{0, -1, -2, -3, 1});

               for (Direction dir : HORIZONTAL_DIRS) {
                  for (int dy : dyOrder) {
                     BlockPos next = cur.offset(dir).up(dy);
                     if (next.getY() >= minY && next.getY() <= maxY && canStepBetween(world, cur, next, config)) {
                        double stepCost = 0.7 + breakCostForStep(world, cur, next) + (dy != 0 ? 0.55 : 0.0) + turnCost(parent, cur, dir);
                        double tentativeG = node.g + stepCost;
                        if (tentativeG < gScore.getOrDefault(next, Double.MAX_VALUE)) {
                           gScore.put(next, tentativeG);
                           parent.put(next, cur);
                           open.add(new AStarNode(next, tentativeG, tentativeG + oreHeuristic(next, dropBlock, goalY)));
                        }
                     }
                  }
               }
            }
         }
      }

      return bestGoal == null ? null : reconstructPath(parent, bestGoal);
   }

   private static boolean canReturnToY(World world, BlockPos from, int targetY, AutoMinerConfig config) {
      if (from.getY() == targetY) {
         return true;
      } else {
         ArrayDeque<BlockPos> q = new ArrayDeque<>();
         Set<BlockPos> seen = new HashSet<>();
         q.add(from);
         seen.add(from);
         int visited = 0;
         int maxDist = Math.max(8, Math.abs(targetY - from.getY()) + 5);

         while (!q.isEmpty() && visited < 220) {
            BlockPos cur = q.poll();
            visited++;
            if (cur.getY() == targetY) {
               return true;
            }

            if (cur.getManhattanDistance(from) < maxDist) {
               int stepY = Integer.compare(targetY, cur.getY());

               for (Direction d : HORIZONTAL_DIRS) {
                  for (int dy : new int[]{stepY, 0}) {
                     BlockPos next = cur.offset(d).up(dy);
                     if (!seen.contains(next) && canStepBetween(world, cur, next, config)) {
                        seen.add(next);
                        q.add(next);
                     }
                  }
               }
            }
         }

         return false;
      }
   }

   private static List<BlockPos> findSafeForwardDetour(World world, BlockPos start, AutoMinerConfig config, boolean returnToBaseY) {
      Direction right = tunnelDir.rotateYClockwise();
      Direction left = tunnelDir.rotateYCounterclockwise();
      Direction preferredSide = avoidSideBias >= 0 ? right : left;
      Direction secondarySide = avoidSideBias >= 0 ? left : right;
      Direction[] searchDirs = new Direction[]{tunnelDir, preferredSide, secondarySide, tunnelDir.getOpposite()};
      int minDetourY = Math.max(world.getBottomY() + 2, Math.min(baseY, start.getY()) - 3);
      int maxDetourY = Math.min(world.getTopYInclusive() - 2, Math.max(baseY, start.getY()) + 3);
      PriorityQueue<AStarNode> open = new PriorityQueue<>(Comparator.comparingDouble(AStarNode::f));
      Map<BlockPos, BlockPos> parent = new HashMap<>();
      Map<BlockPos, Double> gScore = new HashMap<>();
      open.add(new AStarNode(start, 0.0, 0.0));
      parent.put(start, null);
      gScore.put(start, 0.0);
      BlockPos bestForwardGoal = null;
      double bestForwardScore = Double.MAX_VALUE;
      BlockPos bestLateralFallback = null;
      double bestLateralScore = -Double.MAX_VALUE;
      int visited = 0;

      while (!open.isEmpty() && visited < 850) {
         AStarNode node = open.poll();
         BlockPos cur = node.pos;
         if (!(node.g > gScore.getOrDefault(cur, Double.MAX_VALUE) + 1.0E-6)) {
            visited++;
            int forwardProg = forwardProgress(start, cur, tunnelDir);
            int sideDelta = forwardProgress(start, cur, right);
            if (!cur.equals(start)) {
               if (returnToBaseY && cur.getY() == baseY) {
                  double score = node.g - forwardProg * 0.6;
                  if (score < bestForwardScore) {
                     bestForwardScore = score;
                     bestForwardGoal = cur;
                     if (forwardProg >= 1 && node.g <= 6.0) {
                        break;
                     }
                  }
               } else if (!returnToBaseY) {
                  if (forwardProg >= 1 && canStepBetween(world, cur, cur.offset(tunnelDir), config)) {
                     double yPenalty = Math.abs(cur.getY() - baseY) * 2.2;
                     double score = node.g + yPenalty + (forwardProg == 1 ? 1.5 : 0.0);
                     if (score < bestForwardScore) {
                        bestForwardScore = score;
                        bestForwardGoal = cur;
                        if (cur.getY() == baseY && forwardProg >= 2 && node.g <= 7.0) {
                           break;
                        }
                     }
                  } else if (forwardProg >= 1 || consecutiveLateralDetours == 0 && Math.abs(sideDelta) >= 2 && sideDelta * avoidSideBias > 0) {
                     double latScore = forwardProg * 14.0 + sideDelta * avoidSideBias * 2.0 - Math.abs(cur.getY() - baseY) * 3.0 - node.g * 0.4;
                     if (latScore > bestLateralScore) {
                        bestLateralScore = latScore;
                        bestLateralFallback = cur;
                     }
                  }
               } else {
                  int distNow = Math.abs(cur.getY() - baseY);
                  int distStart = Math.abs(start.getY() - baseY);
                  if (distNow < distStart) {
                     double latScore = (distStart - distNow) * 20.0 + forwardProg * 2.0 - node.g;
                     if (latScore > bestLateralScore) {
                        bestLateralScore = latScore;
                        bestLateralFallback = cur;
                     }
                  }
               }
            }

            if (!(node.g >= 24.0) && cur.getManhattanDistance(start) < 18) {
               int[] dyOrder;
               if (returnToBaseY && cur.getY() != baseY) {
                  int toBase = Integer.compare(baseY, cur.getY());
                  dyOrder = toBase < 0 ? new int[]{-3, -2, -1, 0, 1} : new int[]{1, 0, -1, -2};
               } else if (cur.getY() == baseY) {
                  dyOrder = new int[]{0, 1, -1, -2, -3};
               } else {
                  int toBase = Integer.compare(baseY, cur.getY());
                  dyOrder = toBase < 0 ? new int[]{-3, -2, -1, 0, 1} : new int[]{1, 0, -1, -2};
               }

               for (Direction dir : searchDirs) {
                  for (int dy : dyOrder) {
                     BlockPos next = cur.offset(dir).up(dy);
                     if (next.getY() >= minDetourY && next.getY() <= maxDetourY && canStepBetween(world, cur, next, config)) {
                        int blocksToBreak = countBlocksToBreakForStep(world, cur, next);
                        double stepCost = 1.0 + turnCost(parent, cur, dir) + blocksToBreak * 0.35 + (dy != 0 ? 0.65 : 0.0) + Math.abs(next.getY() - baseY) * 0.85;
                        double tentativeG = node.g + stepCost;
                        if (tentativeG < gScore.getOrDefault(next, Double.MAX_VALUE)) {
                           gScore.put(next, tentativeG);
                           parent.put(next, cur);
                           double h = returnToBaseY
                              ? Math.abs(next.getY() - baseY) * 1.2
                              : Math.max(0, 2 - forwardProgress(start, next, tunnelDir)) * 0.8 + Math.abs(next.getY() - baseY) * 0.7;
                           open.add(new AStarNode(next, tentativeG, tentativeG + h));
                        }
                     }
                  }
               }
            }
         }
      }

      BlockPos chosen = bestForwardGoal != null ? bestForwardGoal : bestLateralFallback;
      if (chosen == null) {
         return null;
      } else {
         if (bestForwardGoal != null) {
            consecutiveLateralDetours = 0;
            int sideMove = forwardProgress(start, chosen, right);
            if (sideMove != 0) {
               avoidSideBias = sideMove > 0 ? 1 : -1;
            }
         } else if (forwardProgress(start, chosen, tunnelDir) <= 0) {
            consecutiveLateralDetours++;
         }

         return reconstructPath(parent, chosen);
      }
   }

   private static List<BlockPos> reconstructPath(Map<BlockPos, BlockPos> parent, BlockPos goal) {
      List<BlockPos> result = new ArrayList<>();
      BlockPos cur = goal;

      while (cur != null && parent.get(cur) != null) {
         result.add(cur);
         cur = parent.get(cur);
      }

      Collections.reverse(result);
      return result;
   }

   private static boolean isPathStillSafe(World world, BlockPos start, ArrayDeque<BlockPos> currentPath, AutoMinerConfig config) {
      if (currentPath.isEmpty()) {
         return true;
      } else {
         boolean skipFirst = false;
         if (currentPath.size() >= 2) {
            Iterator<BlockPos> peek = currentPath.iterator();
            peek.next();
            if (start.equals(peek.next())) {
               skipFirst = true;
            }
         }

         BlockPos prev = start;
         boolean first = true;

         for (BlockPos step : currentPath) {
            if (skipFirst) {
               skipFirst = false;
            } else if (!step.equals(prev)) {
               if (first && prev.getX() == step.getX() && prev.getZ() == step.getZ() && prev.getY() > step.getY() && prev.getY() <= step.getY() + 3) {
                  if (isTempBlocked(step) || !isSafeStandPos(world, step, config)) {
                     return false;
                  }

                  prev = step;
                  first = false;
               } else {
                  if (!canStepBetween(world, prev, step, config)) {
                     int mh = Math.abs(step.getX() - prev.getX()) + Math.abs(step.getZ() - prev.getZ());
                     int stepDy = step.getY() - prev.getY();
                     boolean midAirDiagOk = first
                        && mh == 2
                        && stepDy >= -3
                        && stepDy <= 1
                        && !isTempBlocked(step)
                        && isSafeStandPos(world, step, config)
                        && isPassable(world, step, world.getBlockState(step))
                        && isPassable(world, step.up(), world.getBlockState(step.up()));
                     if (!midAirDiagOk) {
                        return false;
                     }
                  }

                  prev = step;
                  first = false;
               }
            } else {
               if (currentPath.size() == 1 && !isSafeStandPos(world, step, config)) {
                  return false;
               }

               first = false;
            }
         }

         return true;
      }
   }

   private static boolean isPathValidForTarget(World world, BlockPos feet, ArrayDeque<BlockPos> currentPath, BlockPos targetOre, AutoMinerConfig config) {
      if (currentPath.isEmpty()) {
         return false;
      } else {
         BlockPos last = currentPath.peekLast();
         if (last.equals(targetOre.up())) {
            return false;
         } else {
            Vec3d lastEye = new Vec3d(last.getX() + 0.5, last.getY() + 1.62, last.getZ() + 0.5);
            return lastEye.squaredDistanceTo(Vec3d.ofCenter(targetOre)) <= 18.0625
               && isSafeStandPos(world, last, config)
               && isPathStillSafe(world, feet, currentPath, config);
         }
      }
   }

   static boolean canStepBetween(World world, BlockPos from, BlockPos to, AutoMinerConfig config) {
      int manhattanHoriz = Math.abs(to.getX() - from.getX()) + Math.abs(to.getZ() - from.getZ());
      int dy = to.getY() - from.getY();
      if (manhattanHoriz != 1 || dy < -3 || dy > 1) {
         return false;
      } else if (isTempBlocked(to)) {
         return false;
      } else if (!isSafeStandPos(world, to, config)) {
         return false;
      } else {
         if (dy > 0) {
            BlockPos headClear = from.up(2);
            if (!isPassable(world, headClear, world.getBlockState(headClear)) && !isSafeToBreak(world, headClear, config)) {
               return false;
            }
         } else if (dy == -1) {
            BlockPos dropHead = to.up(2);
            if (!isPassable(world, dropHead, world.getBlockState(dropHead)) && !isSafeToBreak(world, dropHead, config)) {
               return false;
            }
         } else if (dy <= -2) {
            for (int y = to.getY(); y < from.getY(); y++) {
               BlockPos p = new BlockPos(to.getX(), y, to.getZ());
               BlockState st = world.getBlockState(p);
               if (isDangerousBlock(st) || !st.getFluidState().isEmpty() || !isPassable(world, p, st)) {
                  return false;
               }
            }

            for (int yx = from.getY(); yx <= from.getY() + 1; yx++) {
               BlockPos lip = new BlockPos(to.getX(), yx, to.getZ());
               BlockState lipSt = world.getBlockState(lip);
               if (isDangerousBlock(lipSt) || !lipSt.getFluidState().isEmpty()) {
                  return false;
               }

               if (!isPassable(world, lip, lipSt) && !isSafeToBreak(world, lip, config)) {
                  return false;
               }
            }
         }

         return true;
      }
   }

   private static boolean isSafeStandPos(World world, BlockPos feetPos, AutoMinerConfig config) {
      long key = feetPos.asLong();
      byte known = STAND.get(key);
      if (known == 0) {
         known = (byte)(checkSafeStandPos(world, feetPos, config) ? 1 : 2);
         STAND.put(key, known);
      }

      return known == 1;
   }

   private static boolean checkSafeStandPos(World world, BlockPos feetPos, AutoMinerConfig config) {
      if (!isSafeFloor(world, feetPos.down(), config)) {
         return false;
      } else {
         BlockPos headPos = feetPos.up();
         BlockState feetState = world.getBlockState(feetPos);
         BlockState headState = world.getBlockState(headPos);
         boolean ignoreWater = waterEscapeTicks > 0;
         if (MobGuard.isCreeperNear(feetPos) || tickCounter > pilesAllowedUntil && isTallPile(world, feetPos)) {
            return false;
         }

         if (!isDangerousBlock(feetState) || ignoreWater && isHarmlessWater(feetState)) {
            if (!isDangerousBlock(headState) || ignoreWater && isHarmlessWater(headState)) {
               if (!isPassable(world, feetPos, feetState) && (!ignoreWater || !isHarmlessWater(feetState)) && !isSafeToBreak(world, feetPos, config)) {
                  return false;
               } else if (!isPassable(world, headPos, headState) && (!ignoreWater || !isHarmlessWater(headState)) && !isSafeToBreak(world, headPos, config)) {
                  return false;
               } else {
                  if (config.avoidAllHazards) {
                     if (hasFluidOrHazardCeiling(world, headPos.up(), ignoreWater)) {
                        return false;
                     }

                     for (Direction dir : HORIZONTAL_DIRS) {
                        if (isAdjacentSpaceHazard(world.getBlockState(feetPos.offset(dir)), ignoreWater)
                           || isAdjacentSpaceHazard(world.getBlockState(headPos.offset(dir)), ignoreWater)) {
                           return false;
                        }
                     }
                  }

                  return true;
               }
            } else {
               return false;
            }
         } else {
            return false;
         }
      }
   }

   private static boolean isHarmlessWater(BlockState state) {
      return state.isOf(Blocks.WATER) || !state.getFluidState().isEmpty() && !state.isOf(Blocks.LAVA) && !state.getFluidState().isIn(FluidTags.LAVA);
   }

   private static boolean isSafeFloor(World world, BlockPos floorPos, AutoMinerConfig config) {
      BlockState state = world.getBlockState(floorPos);
      if (isDangerousBlock(state) || !state.getFluidState().isEmpty()) {
         return false;
      } else if (!state.isAir() && !state.getCollisionShape(world, floorPos).isEmpty()) {
         if (state.getCollisionShape(world, floorPos).getMax(Axis.Y) < 0.85) {
            return false;
         } else {
            if (config.avoidAllHazards && state.getBlock() instanceof FallingBlock) {
               BlockState under = world.getBlockState(floorPos.down());
               if (under.isAir() || !under.getFluidState().isEmpty() && (waterEscapeTicks <= 0 || !isHarmlessWater(under))) {
                  return false;
               }
            }

            return true;
         }
      } else {
         return false;
      }
   }

   static boolean isSafeToBreak(World world, BlockPos pos, AutoMinerConfig config) {
      long key = pos.asLong();
      byte known = BREAK.get(key);
      if (known == 0) {
         known = (byte)(checkSafeToBreak(world, pos, config) ? 1 : 2);
         BREAK.put(key, known);
      }

      return known == 1;
   }

   private static boolean checkSafeToBreak(World world, BlockPos pos, AutoMinerConfig config) {
      BlockState state = world.getBlockState(pos);
      if (isDangerousBlock(state) || !state.getFluidState().isEmpty()) {
         return false;
      } else if (isPassable(world, pos, state)) {
         return true;
      } else if (MobGuard.isCreeperBehind(pos)) {
         return false;
      } else if (state.getHardness(world, pos) < 0.0F || Barrier.isBeyond(pos, 1)) {
         return false;
      } else if (!config.avoidAllHazards) {
         return true;
      } else {
         boolean ignoreWater = waterEscapeTicks > 0;
         // Uciekając z płynącej wody, nie wolno przebić się do jeziora. Chyba że bot sam w nim stoi.
         boolean keepLakesShut = ignoreWater && !isInStillWater();

         // Rudę przy wodzie też warto wykopać, jeśli jest czym zatkać dziurę.
         ignoreWater = ignoreWater || canPlug && config.isTargetOreBlock(state.getBlock());
         keepLakesShut = keepLakesShut && !(canPlug && config.isTargetOreBlock(state.getBlock()));
         for (Direction dir : Direction.values()) {
            BlockState neighbor = world.getBlockState(pos.offset(dir));
            if (isFluidHazard(neighbor, ignoreWater) || keepLakesShut && neighbor.getFluidState().isStill()) {
               return false;
            }
         }

         BlockPos up = pos.up();

         for (int i = 0; i < 3; i++) {
            BlockState upState = world.getBlockState(up);
            if (!(upState.getBlock() instanceof FallingBlock)) {
               break;
            }

            up = up.up();
            BlockState aboveFalling = world.getBlockState(up);
            if (isFluidHazard(aboveFalling, ignoreWater)) {
               return false;
            }
         }

         return true;
      }
   }

   private static boolean isInStillWater() {
      ClientPlayerEntity player = MinecraftClient.getInstance().player;
      return player != null
         && (player.getEntityWorld().getFluidState(player.getBlockPos()).isStill()
            || player.getEntityWorld().getFluidState(player.getBlockPos().up()).isStill());
   }

   /**
    * Ile tików odkopywania spadnie z góry, gdy bot wykopie ten blok. 0: nic się nie zapadnie, bo nad blokiem
    * jest kamień albo powietrze. Żwir, który wisi nad pustym miejscem, spada dopiero, gdy coś zmieni się tuż obok niego.
    */
   private static int collapseTicks(World world, BlockPos top) {
      if (isPassable(world, top, world.getBlockState(top))) {
         return 0;
      }

      int ticks = 0;
      for (int i = 1; i <= 12; i++) {
         BlockPos p = top.up(i);
         if (!(world.getBlockState(p).getBlock() instanceof FallingBlock)) {
            break;
         }

         ticks += Pickaxe.ticks(world, p);
      }

      return ticks;
   }

   /** Przejście tędy zawali wysoki słup żwiru, więc obejść go jest szybciej niż odkopywać. */
   private static boolean isTallPile(World world, BlockPos feet) {
      int ticks = collapseTicks(world, feet.up());
      if (ticks == 0) {
         return false;
      }

      for (BlockPos p : new BlockPos[]{feet, feet.up()}) {
         if (world.getBlockState(p).getBlock() instanceof FallingBlock) {
            ticks += Pickaxe.ticks(world, p);
         }
      }

      return ticks > 45;
   }

   /** Żwir albo piasek właśnie tu spada lub zaraz spadnie. Wejście pod niego to duszenie się. */
   private static boolean isPileFalling(World world, BlockPos cell) {
      if (fallingPileCol != null && tickCounter <= fallingPileHoldUntilTick && fallingPileCol.getX() == cell.getX() && fallingPileCol.getZ() == cell.getZ()) {
         return true;
      }

      Box col = new Box(cell.getX(), cell.getY(), cell.getZ(), cell.getX() + 1.0, cell.getY() + 12.0, cell.getZ() + 1.0);
      return !world.getEntitiesByClass(FallingBlockEntity.class, col, e -> !e.isRemoved()).isEmpty();
   }

   /** Głowa w żwirze: bot wychodzi obok i stamtąd go odkopuje. Kopiąc od środka, dusiłby się, dopóki cały nie spadnie. */
   private static boolean stepOutOfPile(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config) {
      double eyeY = player.getEyeY();
      boolean buried = false;
      for (int i = 0; i < 4; i++) {
         BlockPos p = BlockPos.ofFloored(player.getX() + ((i & 1) == 0 ? -0.26 : 0.26), eyeY, player.getZ() + ((i & 2) == 0 ? -0.26 : 0.26));
         buried |= world.getBlockState(p).getBlock() instanceof FallingBlock;
      }

      if (!buried) {
         return false;
      }

      BlockPos feet = player.getBlockPos();
      BlockPos best = null;
      double bestDist = Double.MAX_VALUE;
      if (!isPileFalling(world, feet)
         && !(world.getBlockState(feet).getBlock() instanceof FallingBlock)
         && !(world.getBlockState(feet.up()).getBlock() instanceof FallingBlock)) {
         best = feet;
      } else {
         for (Direction dir : HORIZONTAL_DIRS) {
            BlockPos side = feet.offset(dir);
            double dist = player.squaredDistanceTo(side.getX() + 0.5, player.getY(), side.getZ() + 0.5);
            for (int dy = 0; dy >= -2; dy--) {
               BlockPos next = side.up(dy);
               if (dist < bestDist
                  && canStepBetween(world, feet, next, config)
                  && countBlocksToBreakForStep(world, feet, next) == 0
                  && !isPileFalling(world, next)) {
                  best = next;
                  bestDist = dist;
                  break;
               }
            }
         }
      }

      if (best == null) {
         return false;
      }

      cancelMining(client);
      path.clear();
      state = State.AVOIDING;
      detail = "wychodzę spod żwiru";
      steerTo(client, player, best.getX() + 0.5, best.getZ() + 0.5, false);
      return true;
   }

   private static boolean isFluidHazard(BlockState state, boolean ignoreWater) {
      if (state.isOf(Blocks.LAVA) || state.getFluidState().isIn(FluidTags.LAVA)) {
         return true;
      } else {
         return ignoreWater ? false : !state.getFluidState().isEmpty() || state.isOf(Blocks.WATER);
      }
   }

   private static boolean hasFluidOrHazardCeiling(World world, BlockPos ceilingPos, boolean ignoreWater) {
      BlockState state = world.getBlockState(ceilingPos);
      if (isFluidHazard(state, ignoreWater) || state.isOf(Blocks.POINTED_DRIPSTONE)) {
         return true;
      } else if (state.getBlock() instanceof FallingBlock) {
         BlockState above = world.getBlockState(ceilingPos.up());
         return isFluidHazard(above, ignoreWater);
      } else {
         return false;
      }
   }

   private static boolean isAdjacentSpaceHazard(BlockState state, boolean ignoreWater) {
      return isFluidHazard(state, ignoreWater)
         || state.isOf(Blocks.FIRE)
         || state.isOf(Blocks.SOUL_FIRE)
         || state.isOf(Blocks.CACTUS)
         || state.isOf(Blocks.SWEET_BERRY_BUSH);
   }

   private static boolean isDangerousBlock(BlockState state) {
      return !state.getFluidState().isEmpty() || DANGEROUS_BLOCKS.contains(state.getBlock());
   }

   private static boolean isPassable(World world, BlockPos pos, BlockState state) {
      return state.isAir() || state.getCollisionShape(world, pos).isEmpty() && !isDangerousBlock(state);
   }

   private static boolean isOutlineOnlySoftBlock(World world, BlockPos pos, BlockState state) {
      return !state.isAir()
         && state.getFluidState().isEmpty()
         && !isDangerousBlock(state)
         && state.getCollisionShape(world, pos).isEmpty()
         && !state.getOutlineShape(world, pos).isEmpty()
         && state.getHardness(world, pos) >= 0.0F;
   }

   private static boolean isBlockFinishedBreaking(World world, BlockPos pos, BlockState state, boolean wasOutlineSoft) {
      return !wasOutlineSoft ? isPassable(world, pos, state) : state.isAir() || state.getOutlineShape(world, pos).isEmpty();
   }

   private static boolean selectBestTool(MinecraftClient client, ClientPlayerEntity player, BlockState state, boolean isOre) {
      int currentSlot = getSelectedSlot(player);
      int bestSlot = currentSlot;
      float bestScore = toolScore(player.getInventory().getStack(currentSlot), state, isOre);

      for (int i = 0; i < 9; i++) {
         ItemStack stack = player.getInventory().getStack(i);
         float score = toolScore(stack, state, isOre);
         if (score > bestScore + 0.1F) {
            bestScore = score;
            bestSlot = i;
         }
      }

      boolean switched = bestSlot != currentSlot;
      if (switched) {
         setSelectedSlot(client, player, bestSlot);
      }

      activeEffLevel = getEnchantLevel(player.getInventory().getStack(bestSlot), "minecraft:efficiency");
      return switched;
   }

   private static float toolScore(ItemStack stack, BlockState state, boolean isOre) {
      if (stack.isEmpty()) {
         return 1.0F;
      } else if (stack.isDamageable() && stack.getMaxDamage() - stack.getDamage() <= 3) {
         return 0.5F;
      } else {
         float base = stack.getMiningSpeedMultiplier(state);
         float score = base;
         int eff = getEnchantLevel(stack, "minecraft:efficiency");
         if (base > 1.0F && eff > 0) {
            score = base + (eff * eff + 1.0F);
         }

         boolean suitable = stack.isSuitableFor(state);
         if (suitable) {
            score += 6.0F;
            if (isOre) {
               int fortune = getEnchantLevel(stack, "minecraft:fortune");
               int silk = getEnchantLevel(stack, "minecraft:silk_touch");
               if (fortune > 0) {
                  score += 20.0F + fortune * 5.0F;
               } else if (silk > 0) {
                  score += 10.0F;
               }
            }
         }

         return score;
      }
   }

   static int getEnchantLevel(ItemStack stack, String enchantId) {
      if (stack != null && !stack.isEmpty()) {
         ItemEnchantmentsComponent comp = stack.get(DataComponentTypes.ENCHANTMENTS);
         if (comp != null && !comp.isEmpty()) {
            for (it.unimi.dsi.fastutil.objects.Object2IntMap.Entry<RegistryEntry<Enchantment>> entry : comp.getEnchantmentEntries()) {
               String id = entry.getKey().getKey().map(k -> k.getValue().toString()).orElse(entry.getKey().getIdAsString());
               if (enchantId.equals(id)) {
                  return entry.getIntValue();
               }
            }

            return 0;
         } else {
            return 0;
         }
      } else {
         return 0;
      }
   }

   static void aimAngles(float targetYaw, float targetPitch, float responsiveness, float maxDegPerSec) {
      aimTargetYaw = targetYaw;
      aimTargetPitch = MathHelper.clamp(targetPitch, -90.0F, 90.0F);
      // Gdy bloki pękają od razu, kopanie jest tak szybkie jak kamera.
      boolean instant = Pickaxe.level() >= 10;
      aimResponsiveness = instant ? responsiveness * 2.0F : responsiveness;
      aimMaxDegPerSec = instant ? maxDegPerSec * 2.6F : maxDegPerSec;
      aimActive = true;
   }

   static void aimToward(ClientPlayerEntity player, Vec3d target, float responsiveness, float maxDegPerSec) {
      Vec3d eye = player.getEyePos();
      double dx = target.x - eye.x;
      double dy = target.y - eye.y;
      double dz = target.z - eye.z;
      double horiz = Math.sqrt(dx * dx + dz * dz);
      aimAngles(
         (float)(Math.toDegrees(Math.atan2(dz, dx)) - 90.0), (float)(-Math.toDegrees(Math.atan2(dy, Math.max(1.0E-4, horiz)))), responsiveness, maxDegPerSec
      );
   }

   /**
    * Na co patrzy gracz w tej chwili. Zwykły celownik gry jest z początku ticku, więc tuż po zniszczeniu
    * bloku pokazuje jeszcze stary blok i na każdym kosztowałoby to jeden tick.
    */
   private static HitResult aimedAt(MinecraftClient client, ClientPlayerEntity player) {
      return client.currentScreen == null && client.crosshairTarget instanceof net.minecraft.util.hit.EntityHitResult entity
         ? entity
         : player.raycast(4.5, 1.0F, false);
   }

   /**
    * W powietrzu kopie się 5 razy wolniej, a po bloku, który nie pękł od razu, gra dolicza przerwę. Szybciej
    * jest wylądować i zniszczyć go w jeden tick.
    */
   private static boolean waitsForGround(ClientWorld world, BlockPos pos) {
      ClientPlayerEntity player = MinecraftClient.getInstance().player;
      if (player == null || player.isOnGround() || player.isTouchingWater() || player.isClimbing() || airTicks > 10) {
         return false;
      }

      float delta = world.getBlockState(pos).calcBlockBreakingDelta(player, world, pos);
      return delta < 1.0F && delta * 5.0F >= 1.0F;
   }

   /** Wolne albo pęknie w jeden tick, zanim bot tam dobiegnie. */
   private static boolean isOpenSoon(World world, BlockPos pos, AutoMinerConfig config) {
      return isPassable(world, pos, world.getBlockState(pos))
         || Pickaxe.level() >= 10 && Pickaxe.isInstant(world, pos) && isSafeToBreak(world, pos, config);
   }

   /** Blok, przez który bot i tak zaraz przejdzie. Podłoga się nie liczy. */
   private static boolean isOnPath(BlockPos pos) {
      int steps = 0;
      for (BlockPos step : path) {
         if (pos.equals(step.down())) {
            return false;
         } else if (pos.equals(step) || pos.equals(step.up())) {
            return true;
         } else if (++steps >= 4) {
            break;
         }
      }

      return false;
   }

   /**
    * Kamera jedzie także między decyzją bota a ruchem gry, a Eff 10 niszczy blok w jeden tick. Bez tego bot
    * psułby to, co akurat minie celownik, na przykład podłogę pod schodkiem.
    */
   public static boolean refusesBreak(BlockPos pos) {
      ClientWorld world = MinecraftClient.getInstance().world;
      if (running && world != null && waitsForGround(world, pos)) {
         return true;
      }

      return running
         && world != null
         && !mayBreak.contains(pos)
         && !veinQueue.contains(pos)
         && !(isOnPath(pos) && isSafeToBreak(world, pos, AutoMinerClient.getConfig()))
         && !isOutlineOnlySoftBlock(world, pos, world.getBlockState(pos));
   }

   /**
    * Po zniszczeniu bloku gra robi przerwę 5 ticków, która mija tylko przy wciśniętym przycisku i celowniku
    * na jakimś bloku. Kamera jedzie wtedy do następnego, a w trakcie przerwy nic po drodze się nie niszczy.
    */
   private static void holdAttackAfterBreak(MinecraftClient client, ClientPlayerEntity player, ClientWorld world, AutoMinerConfig config) {
      if (running
         && tickCounter - lastBreakTick <= 4L
         && !eating
         && stashPhase == StashPhase.NONE
         && sellPhase == SellPhase.NONE
         && !client.options.attackKey.isPressed()
         && client.currentScreen == null
         && client.mouse.isCursorLocked()
         && aimedAt(client, player) instanceof BlockHitResult hit
         && hit.getType() == Type.BLOCK
         && isSafeToBreak(world, hit.getBlockPos(), config)) {
         client.options.attackKey.setPressed(true);
      }
   }

   /** Zatyka dziurę po bloku, za którym była woda, zanim zaleje tunel. */
   private static boolean plugLeak(MinecraftClient client, ClientPlayerEntity player, ClientWorld world) {
      if (plugPos == null) {
         return false;
      }

      // Kamień wstawiony w leżącą rudę wypchnąłby ją do wody. Prąd sam wyniesie ją do gracza, więc bot chwilę czeka.
      boolean oreInside = tickCounter < plugFrom
         || tickCounter < plugUntil - 45L
            && !world.getEntitiesByClass(ItemEntity.class, new Box(plugPos), e -> !e.isRemoved() && isValuableOreDrop(e, AutoMinerClient.getConfig())).isEmpty();
      if (!oreInside
         && (tickCounter > plugUntil
            || !world.getBlockState(plugPos).isReplaceable()
            || !MobGuard.fill(client, player, world, plugPos, tickCounter))) {
         plugPos = null;
         return false;
      }

      if (oreInside) {
         releaseMovementKeys(client);
         aimActive = false;
      }

      cancelMining(client);
      anchorX = Double.NaN;
      anchorTick = tickCounter;
      state = State.AVOIDING;
      detail = "zatykam wodę";
      return true;
   }

   static void beginBridge(MinecraftClient client, String what) {
      cancelMining(client);
      path.clear();
      recenterTicks = 0;
      stuckWalkTicks = 0;
      anchorX = Double.NaN;
      anchorTick = tickCounter;
      state = State.AVOIDING;
      detail = what;
   }

   /** Przerywa to, co bot akurat robił, i oddaje sterowanie obronie. */
   static void beginDefense(MinecraftClient client, String mob) {
      if (eating) {
         finishEating(client);
      }

      cancelMining(client);
      path.clear();
      activeOreTarget = null;
      recenterTicks = 0;
      stuckBreakTarget = null;
      stuckWalkTicks = 0;
      lastBreakTick = -100L;
      client.options.useKey.setPressed(false);
      state = State.DEFENDING;
      detail = mob;
   }

   static boolean isBehindTunnel(ClientPlayerEntity player, Entity e) {
      return (e.getX() - player.getX()) * tunnelDir.getOffsetX() + (e.getZ() - player.getZ()) * tunnelDir.getOffsetZ() < -1.0;
   }

   private static float yawTo(ClientPlayerEntity player, double x, double z) {
      return (float)(Math.toDegrees(Math.atan2(z - player.getZ(), x - player.getX())) - 90.0);
   }

   private static float aimError(ClientPlayerEntity player) {
      return Math.max(Math.abs(MathHelper.wrapDegrees(aimTargetYaw - player.getYaw())), Math.abs(aimTargetPitch - player.getPitch()));
   }

   private static boolean isMoving(MinecraftClient client) {
      return client.options.forwardKey.isPressed()
         || client.options.backKey.isPressed()
         || client.options.leftKey.isPressed()
         || client.options.rightKey.isPressed();
   }

   /** Kierunek marszu, który nie musi być kierunkiem patrzenia. */
   private static float walkYaw(MinecraftClient client, ClientPlayerEntity player) {
      return isMoving(client) ? moveYaw : player.getYaw();
   }

   /** Idzie w stronę świata podaną kątem, dobierając klawisze do tego, gdzie patrzy kamera. */
   private static void steer(MinecraftClient client, ClientPlayerEntity player, float worldYaw) {
      moveYaw = worldYaw;
      float rel = MathHelper.wrapDegrees(worldYaw - player.getYaw());
      float abs = Math.abs(rel);
      client.options.forwardKey.setPressed(abs < 67.5F);
      client.options.backKey.setPressed(abs > 112.5F);
      client.options.rightKey.setPressed(rel > 22.5F && rel < 157.5F);
      client.options.leftKey.setPressed(rel < -22.5F && rel > -157.5F);
      client.options.sprintKey.setPressed(false);
      client.options.sneakKey.setPressed(false);
      client.options.jumpKey.setPressed(false);
   }

   /** Idzie do punktu bez ruszania kamerą. Przy stopThere puszcza klawisze na tyle wcześnie, żeby nie przejechać celu. */
   static void steerTo(MinecraftClient client, ClientPlayerEntity player, double x, double z, boolean stopThere) {
      double dx = x - player.getX();
      double dz = z - player.getZ();
      if (stopThere) {
         double glide = player.isOnGround() ? 1.2 : 2.5;
         double rx = dx - player.getVelocity().x * glide;
         double rz = dz - player.getVelocity().z * glide;
         if (rx * rx + rz * rz < 0.01 || rx * dx + rz * dz <= 0.0) {
            releaseMovementKeys(client);
            return;
         }
      }

      if (player.horizontalCollision) {
         // Zaczepił o róg: najpierw wyrównuje w bok, potem idzie dalej.
         double side = Math.min(Math.abs(dx), Math.abs(dz));
         if (side > 0.1) {
            if (Math.abs(dx) < Math.abs(dz)) {
               dz = 0.0;
            } else {
               dx = 0.0;
            }
         }
      }

      steer(client, player, (float)(Math.toDegrees(Math.atan2(dz, dx)) - 90.0));
   }

   /** Punkt bloku najbliższy temu, gdzie już patrzy kamera. */
   private static Vec3d nearestPointTo(ClientPlayerEntity player, Vec3d eye, Box box) {
      Vec3d look = player.getRotationVec(1.0F);
      Vec3d p = eye.add(look.multiply(Math.max(0.1, box.getCenter().subtract(eye).dotProduct(look))));
      double ix = box.getLengthX() * 0.12;
      double iy = box.getLengthY() * 0.12;
      double iz = box.getLengthZ() * 0.12;
      return new Vec3d(
         MathHelper.clamp(p.x, box.minX + ix, box.maxX - ix),
         MathHelper.clamp(p.y, box.minY + iy, box.maxY - iy),
         MathHelper.clamp(p.z, box.minZ + iz, box.maxZ - iz)
      );
   }

   private static Box outlineBox(World world, BlockPos pos) {
      VoxelShape shape = world.getBlockState(pos).getOutlineShape(world, pos);
      return shape.isEmpty() ? new Box(pos) : shape.getBoundingBox().offset(pos);
   }

   private static boolean rayReaches(World world, ClientPlayerEntity player, Vec3d eye, Vec3d point, BlockPos pos) {
      if (eye.squaredDistanceTo(point) > 18.0625) {
         return false;
      }

      BlockHitResult hit = world.raycast(new RaycastContext(eye, point, ShapeType.OUTLINE, FluidHandling.ANY, player));
      return hit.getType() == Type.BLOCK && hit.getBlockPos().equals(pos);
   }

   /** Jeden punkt celowania na cały czas kopania bloku, wybrany tak, żeby kamera ruszyła się jak najmniej. */
   private static Vec3d calmAimPoint(World world, ClientPlayerEntity player, BlockPos pos, Vec3d fallback) {
      Vec3d eye = player.getEyePos();
      if (pos.equals(calmAimBlock) && calmAimPoint != null && rayReaches(world, player, eye, calmAimPoint, pos)) {
         return calmAimPoint;
      }

      Vec3d near = nearestPointTo(player, eye, outlineBox(world, pos));
      calmAimBlock = pos.toImmutable();
      calmAimPoint = fallback;
      for (double k : new double[]{0.0, 0.35, 0.7}) {
         Vec3d point = near.lerp(fallback, k);
         if (rayReaches(world, player, eye, point, pos)) {
            calmAimPoint = point;
            break;
         }
      }

      return calmAimPoint;
   }

   /**
    * Gdy blok już się kopie, celownik przesuwa się po nim w stronę następnego. Dzięki temu kamera płynie
    * od bloku do bloku, a nie czeka i nie skacze.
    */
   private static Vec3d leadAimPoint(World world, ClientPlayerEntity player, BlockPos pos, Vec3d fallback) {
      Vec3d now = calmAimPoint(world, player, pos, fallback);
      if (!pos.equals(leadFor)) {
         leadFor = pos.toImmutable();
         leadTo = nextToMine(world, player, pos);
      }

      if (leadTo == null) {
         return now;
      }

      Vec3d eye = player.getEyePos();
      Box box = outlineBox(world, pos);
      Vec3d toward = Vec3d.ofCenter(leadTo).subtract(eye).normalize();
      Vec3d p = eye.add(toward.multiply(Math.max(0.1, box.getCenter().subtract(eye).dotProduct(toward))));
      Vec3d lead = new Vec3d(
         MathHelper.clamp(p.x, box.minX + 0.14, Math.max(box.minX + 0.14, box.maxX - 0.14)),
         MathHelper.clamp(p.y, box.minY + 0.14, Math.max(box.minY + 0.14, box.maxY - 0.14)),
         MathHelper.clamp(p.z, box.minZ + 0.14, Math.max(box.minZ + 0.14, box.maxZ - 0.14))
      );
      for (double k : new double[]{1.0, 0.6, 0.3}) {
         Vec3d point = now.lerp(lead, k);
         if (rayReaches(world, player, eye, point, pos)) {
            return point;
         }
      }

      return now;
   }

   /** Co będzie kopane zaraz po tym bloku: następny blok na drodze albo następna ruda w zasięgu ręki. */
   private static BlockPos nextToMine(World world, ClientPlayerEntity player, BlockPos pos) {
      Vec3d eye = player.getEyePos();
      BlockPos prev = player.getBlockPos();
      int i = 0;
      for (BlockPos step : path) {
         if (i++ >= 3) {
            break;
         }

         if (!step.equals(prev)) {
            for (BlockPos cell : new BlockPos[]{prev.up(2), step.up(), step}) {
               if ((!cell.equals(prev.up(2)) || step.getY() > prev.getY()) && !cell.equals(pos) && !isPassable(world, cell, world.getBlockState(cell))) {
                  return cell.toImmutable();
               }
            }
         }

         prev = step;
      }

      if (activeOreTarget != null && !activeOreTarget.equals(pos)) {
         return activeOreTarget;
      }

      Vec3d here = Vec3d.ofCenter(pos).subtract(eye).normalize();
      BlockPos best = null;
      double bestScore = Double.MAX_VALUE;
      for (BlockPos ore : veinQueue) {
         if (!ore.equals(pos) && !isTempBlocked(ore)) {
            Vec3d to = Vec3d.ofCenter(ore).subtract(eye);
            double dist = to.length();
            if (dist <= 4.4) {
               double score = dist * 0.6 + Math.acos(MathHelper.clamp(here.dotProduct(to) / dist, -1.0, 1.0)) * 1.2;
               if (score < bestScore) {
                  bestScore = score;
                  best = ore;
               }
            }
         }
      }

      return best;
   }

   /** W drodze patrzy tam, gdzie zaraz będzie kopać, a gdy droga jest wolna, kilka kroków przed siebie. */
   private static void gazeAlongPath(ClientPlayerEntity player, World world) {
      Vec3d eye = player.getEyePos();
      BlockPos prev = player.getBlockPos();
      BlockPos far = null;
      int i = 0;
      for (BlockPos step : path) {
         if (i++ >= 4) {
            break;
         }

         BlockPos block = step.equals(prev) ? null : findNextStepBlockToClear(world, prev, step);
         if (block != null) {
            Vec3d point = nearestPointTo(player, eye, new Box(block));
            aimToward(player, point, Pickaxe.level() >= 10 ? 20.0F : 12.0F, 320.0F);
            if (Math.hypot(point.x - eye.x, point.z - eye.z) < 0.7) {
               // Blok jest prawie pod nogami albo nad głową. Obrót w bok nic tu nie daje, a wygląda jak kręcenie się.
               aimTargetYaw = player.getYaw();
            }

            return;
         }

         prev = step;
         far = step;
      }

      if (path.size() <= 3 && state == State.MINING_ORE && activeOreTarget != null) {
         aimToward(player, nearestPointTo(player, eye, new Box(activeOreTarget)), 12.0F, 320.0F);
      } else if (far != null && Math.hypot(far.getX() + 0.5 - player.getX(), far.getZ() + 0.5 - player.getZ()) > 1.2) {
         float pitch = MathHelper.clamp(16.0F + (player.getBlockPos().getY() - far.getY()) * 7.0F, -8.0F, 34.0F);
         aimAngles(yawTo(player, far.getX() + 0.5, far.getZ() + 0.5), pitch, 12.0F, 320.0F);
      } else {
         aimActive = false;
      }
   }

   /** Dopłata za skręt, żeby droga była prosta, a nie w ząbki. */
   private static double turnCost(Map<BlockPos, BlockPos> parent, BlockPos cur, Direction dir) {
      BlockPos prev = parent.get(cur);
      return prev == null || cur.getX() - prev.getX() == dir.getOffsetX() && cur.getZ() - prev.getZ() == dir.getOffsetZ() ? 0.0 : 0.4;
   }

   private static Direction bestMineFace(Vec3d eye, BlockPos pos) {
      Vec3d diff = eye.subtract(Vec3d.ofCenter(pos));
      return Direction.getFacing(diff.x, diff.y, diff.z);
   }

   private static int forwardProgress(BlockPos from, BlockPos to, Direction dir) {
      return (to.getX() - from.getX()) * dir.getOffsetX() + (to.getZ() - from.getZ()) * dir.getOffsetZ();
   }

   private static void markTempBlocked(BlockPos pos, long durationTicks) {
      tempBlocked.put(pos.toImmutable(), tickCounter + durationTicks);
   }

   private static boolean isTempBlocked(BlockPos pos) {
      Long until = tempBlocked.get(pos);
      return until != null && until > tickCounter;
   }

   private static void cleanupTimers() {
      if ((tickCounter & 15L) == 0L) {
         if (!tempBlocked.isEmpty()) {
            tempBlocked.entrySet().removeIf(ex -> (Long)ex.getValue() <= tickCounter);
         }

         if (!ignoredDropIds.isEmpty()) {
            ignoredDropIds.entrySet().removeIf(ex -> (Long)ex.getValue() <= tickCounter);
         }

         if (!recentMinedOres.isEmpty()) {
            recentMinedOres.entrySet().removeIf(ex -> (Long)ex.getValue() <= tickCounter);
         }

         if (!pendingDropZones.isEmpty()) {
            Iterator<Entry<BlockPos, Long>> pit = pendingDropZones.entrySet().iterator();

            while (pit.hasNext()) {
               Entry<BlockPos, Long> e = pit.next();
               if (e.getValue() <= tickCounter) {
                  pendingDropZoneBornTick.remove(e.getKey());
                  pit.remove();
               }
            }
         }

         if (!antiXrayWatch.isEmpty()) {
            antiXrayWatch.entrySet().removeIf(ex -> (Long)ex.getValue() <= tickCounter);
         }

         if (!breakAttemptExpiry.isEmpty()) {
            Iterator<Entry<BlockPos, Long>> it = breakAttemptExpiry.entrySet().iterator();

            while (it.hasNext()) {
               Entry<BlockPos, Long> e = it.next();
               if (e.getValue() <= tickCounter) {
                  breakAttemptCount.remove(e.getKey());
                  returnedSeen.remove(e.getKey());
                  it.remove();
               }
            }
         }

         if (!recentFailedDirs.isEmpty()) {
            recentFailedDirs.entrySet().removeIf(ex -> (Long)ex.getValue() <= tickCounter);
         }
      }
   }

   private static void cancelMining(MinecraftClient client) {
      if (miningPos != null) {
         miningPos = null;
         miningWasOre = false;
         miningWasFalling = false;
         miningWasOutlineSoft = false;
         miningTicks = 0;
         miningHitTicks = 0;
      }

      client.options.attackKey.setPressed(false);
      if (client.currentScreen != null && client.interactionManager != null && client.interactionManager.isBreakingBlock()) {
         client.interactionManager.cancelBlockBreaking();
      }
   }

   static void releaseMovementKeys(MinecraftClient client) {
      client.options.forwardKey.setPressed(false);
      client.options.sprintKey.setPressed(false);
      client.options.backKey.setPressed(false);
      client.options.leftKey.setPressed(false);
      client.options.rightKey.setPressed(false);
      client.options.jumpKey.setPressed(false);
      client.options.sneakKey.setPressed(false);
   }

   private static void releaseMoveAndAttack(MinecraftClient client) {
      releaseMovementKeys(client);
      cancelMining(client);
   }

   private static void releaseControls(MinecraftClient client) {
      releaseMoveAndAttack(client);
      client.options.useKey.setPressed(false);
   }

   private static int getSelectedSlot(ClientPlayerEntity player) {
      return ((PlayerInventoryAccessor)player.getInventory()).autominer$getSelectedSlot();
   }

   static void setSelectedSlot(MinecraftClient client, ClientPlayerEntity player, int slot) {
      if (slot >= 0 && slot < 9) {
         ((PlayerInventoryAccessor)player.getInventory()).autominer$setSelectedSlot(slot);
      }
   }

   private static void notifyPlayer(MinecraftClient client, String msg) {
      if (client.player != null) {
         client.player.sendMessage(Text.literal(msg), true);
      }
   }

   private static String directionLabel(Direction dir) {
      return switch (dir) {
         case NORTH -> "Północ (N)";
         case SOUTH -> "Południe (S)";
         case EAST -> "Wschód (E)";
         case WEST -> "Zachód (W)";
         default -> dir.asString();
      };
   }

   private record AStarNode(BlockPos pos, double g, double f) {
   }

   private static enum SellPhase {
      NONE,
      WAITING_GUI,
      MOVING_JUNK,
      WAIT_BEFORE_CONFIRM,
      WAIT_AFTER_CONFIRM;
   }

   private static enum StashPhase {
      NONE,
      PREPARE_STAND_STILL,
      SAVE_HOME_SEND,
      SAVE_HOME_GUI,
      SAVE_HOME_CLOSE,
      TP_BASE_SEND,
      TP_BASE_GUI,
      TP_BASE_WAIT,
      BASE_FIND_DROP,
      BASE_DESCEND,
      BASE_WALK_TO_CHEST,
      BASE_OPEN_CHEST,
      BASE_DEPOSIT_GOLD,
      RETURN_HOME_SEND,
      RETURN_HOME_GUI,
      RETURN_HOME_WAIT_TP,
      RETURN_SETTLE;
   }

   public static enum State {
      IDLE("WYŁĄCZONY", -7035976),
      TUNNELING("KOPANIE", -14498466),
      MINING_ORE("RUDA", -13058568),
      COLLECTING("ZBIERANIE", -13315175),
      AVOIDING("OMIJANIE", -680437),
      DEFENDING("OBRONA", -770210),
      EATING("JEDZENIE", -5745161),
      REPAIRING("NAPRAWA", -13058568),
      SELLING("SPRZEDAŻ", -11870592),
      STASHING("ODKŁADANIE", -340971),
      BLOCKED("ZABLOKOWANY", -770210);

      public final String label;
      public final int color;

      private State(String label, int color) {
         this.label = label;
         this.color = color;
      }
   }

   private record VisibleAim(Vec3d aimPoint, Direction face) {
   }
}
