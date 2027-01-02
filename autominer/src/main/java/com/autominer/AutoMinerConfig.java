package com.autominer;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.EnumSet;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.Locale;
import java.util.Set;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.block.Block;
import net.minecraft.registry.Registries;
import net.minecraft.util.Identifier;

public class AutoMinerConfig {
   private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();
   private static final Path CONFIG_PATH = FabricLoader.getInstance().getConfigDir().resolve("autominer.json");
   public int oreScanRadius = 5;
   /** Zasięg dobiera się sam do Efficiency kilofa. */
   public boolean autoRange = true;
   public AutoMinerConfig.YMode yMode = AutoMinerConfig.YMode.AUTO_ORE;
   public int customTargetY = -54;
   public boolean avoidAllHazards = true;
   public boolean autoSprint = true;
   public boolean collectOreDrops = true;
   public boolean mineInEsc = true;
   public boolean autoEat = true;
   public int eatHungerThreshold = 12;
   public boolean autoRepair = true;
   public int repairDurabilityThreshold = 50;
   public boolean autoSellJunk = true;
   public boolean autoStashGold = true;
   public int stashGoldThresholdStacks = 8;
   /** Numer domu, w którym zapisuje się kopalnia. */
   public int mineHome = 5;
   /** Numer domu przy skrzynce. 0: zamiast domu jest komenda. */
   public int baseHome = 3;
   public boolean returnAfterDeath = true;
   public boolean hasShaft = false;
   public int shaftX = 0;
   public int shaftZ = 0;
   public String baseTpCommand = "p dom";
   public boolean hasCustomStashChest = false;
   public int stashChestX = 0;
   public int stashChestY = 0;
   public int stashChestZ = 0;
   public boolean disconnectOnFullInv = true;
   public boolean mobGuard = true;
   public boolean disconnectOnPlayer = true;
   public int playerDisconnectRadius = 50;
   public boolean ignoreNonTabPlayers = false;
   public boolean disconnectOnLowHealth = true;
   public float minHealthHearts = 4.0F;
   public boolean safetyOnlyWhileMining = true;
   public boolean showHud = true;
   /** Czy wbudowane najlepsze ustawienia były już raz włączone. null: plik sprzed tej wersji. */
   public Integer bestApplied;
   public Set<String> selectedOres = defaultOreIds();
   public Set<String> customBlocks = new LinkedHashSet<>();
   /** Bloki wskazane przez gracza jako ściana sektora. */
   public Set<String> barrierBlocks = new LinkedHashSet<>();
   private transient EnumSet<OreType> cachedOreSet;
   private transient Set<Block> cachedCustomBlocks;
   private transient Set<Block> cachedBarrierBlocks;

   /**
    * Ustawienia, z którymi bot kopie najwięcej. Nie zmienia tego, co zależy od gracza: rud, domów, skrzynki
    * i zasad wychodzenia z serwera. Wysokość dobiera tylko przy jednej rudzie, bo wtedy jest jedna najlepsza.
    */
   void applyBest() {
      this.bestApplied = 1;
      this.autoRange = true;
      this.collectOreDrops = true;
      this.autoSprint = true;
      this.mineInEsc = true;
      this.autoEat = true;
      this.eatHungerThreshold = 12;
      this.autoRepair = true;
      this.repairDurabilityThreshold = 50;
      this.autoSellJunk = true;
      this.mobGuard = true;
      this.avoidAllHazards = true;
      if (this.hasOneOre()) {
         this.yMode = AutoMinerConfig.YMode.AUTO_ORE;
      }
   }

   boolean isBest() {
      return this.autoRange
         && this.collectOreDrops
         && this.autoSprint
         && this.mineInEsc
         && this.autoEat
         && this.eatHungerThreshold == 12
         && this.autoRepair
         && this.repairDurabilityThreshold == 50
         && this.autoSellJunk
         && this.mobGuard
         && this.avoidAllHazards
         && (!this.hasOneOre() || this.yMode == AutoMinerConfig.YMode.AUTO_ORE);
   }

   private boolean hasOneOre() {
      return this.selectedOres != null && this.selectedOres.size() == 1 && (this.customBlocks == null || this.customBlocks.isEmpty());
   }

   private static Set<String> defaultOreIds() {
      Set<String> set = new LinkedHashSet<>();

      for (OreType ore : OreType.values()) {
         if (ore.defaultEnabled()) {
            set.add(ore.name());
         }
      }

      return set;
   }

   public static AutoMinerConfig load() {
      if (Files.exists(CONFIG_PATH)) {
         try {
            AutoMinerConfig cfg = GSON.fromJson(Files.readString(CONFIG_PATH), AutoMinerConfig.class);
            if (cfg != null) {
               if (cfg.bestApplied == null) {
                  cfg.applyBest();
                  cfg.save();
               }

               cfg.sanitize();
               return cfg;
            }
         } catch (Exception var1) {
         }
      }

      AutoMinerConfig cfg = new AutoMinerConfig();
      cfg.applyBest();
      cfg.sanitize();
      cfg.save();
      return cfg;
   }

   public void save() {
      this.sanitize();

      try {
         Files.createDirectories(CONFIG_PATH.getParent());
         Files.writeString(CONFIG_PATH, GSON.toJson(this));
      } catch (IOException var2) {
      }
   }

   public void sanitize() {
      this.oreScanRadius = clampInt(this.oreScanRadius, 1, 12);
      if (this.yMode == null) {
         this.yMode = AutoMinerConfig.YMode.AUTO_ORE;
      }

      this.customTargetY = clampInt(this.customTargetY, -59, 250);
      this.eatHungerThreshold = clampInt(this.eatHungerThreshold, 2, 19);
      this.repairDurabilityThreshold = clampInt(this.repairDurabilityThreshold, 5, 300);
      this.mineHome = clampInt(this.mineHome, 1, 27);
      this.baseHome = clampInt(this.baseHome, 0, 27);
      if (this.mineHome == this.baseHome) {
         // Zapis kopalni nie może nadpisać domu przy skrzynce.
         this.mineHome = this.baseHome == 5 ? 4 : 5;
      }

      this.stashGoldThresholdStacks = clampInt(this.stashGoldThresholdStacks, 1, 27);
      if (this.baseTpCommand != null && !this.baseTpCommand.trim().isEmpty()) {
         this.baseTpCommand = this.baseTpCommand.trim();

         while (this.baseTpCommand.startsWith("/")) {
            this.baseTpCommand = this.baseTpCommand.substring(1).trim();
         }

         if (this.baseTpCommand.isEmpty()) {
            this.baseTpCommand = "p dom";
         }
      } else {
         this.baseTpCommand = "p dom";
      }

      this.playerDisconnectRadius = clampInt(this.playerDisconnectRadius, 10, 128);
      this.minHealthHearts = Math.max(1.0F, Math.min(10.0F, Math.round(this.minHealthHearts * 2.0F) / 2.0F));
      if (this.selectedOres == null) {
         this.selectedOres = defaultOreIds();
      }

      if (this.customBlocks == null) {
         this.customBlocks = new LinkedHashSet<>();
      }

      if (this.barrierBlocks == null) {
         this.barrierBlocks = new LinkedHashSet<>();
      }

      this.rebuildCache();
   }

   private void rebuildCache() {
      EnumSet<OreType> set = EnumSet.noneOf(OreType.class);

      for (String name : this.selectedOres) {
         try {
            set.add(OreType.valueOf(name));
         } catch (IllegalArgumentException var6) {
         }
      }

      this.cachedOreSet = set;
      Set<Block> custom = new HashSet<>();

      for (String rawId : this.customBlocks) {
         Identifier id = Identifier.tryParse(normalizeBlockId(rawId));
         if (id != null && Registries.BLOCK.containsId(id)) {
            custom.add(Registries.BLOCK.get(id));
         }
      }

      this.cachedCustomBlocks = custom;
      Set<Block> walls = new HashSet<>();
      for (String rawId : this.barrierBlocks) {
         Identifier id = Identifier.tryParse(rawId);
         if (id != null && Registries.BLOCK.containsId(id)) {
            walls.add(Registries.BLOCK.get(id));
         }
      }

      this.cachedBarrierBlocks = walls;
   }

   public boolean isBarrierBlock(Block block) {
      if (this.cachedBarrierBlocks == null) {
         this.rebuildCache();
      }

      return this.cachedBarrierBlocks.contains(block);
   }

   public void addBarrierBlock(Block block) {
      this.barrierBlocks.add(Registries.BLOCK.getId(block).toString());
      this.rebuildCache();
      this.save();
   }

   public void clearBarrierBlocks() {
      this.barrierBlocks.clear();
      this.rebuildCache();
      this.save();
   }

   public boolean isOreSelected(OreType ore) {
      if (this.cachedOreSet == null) {
         this.rebuildCache();
      }

      return this.cachedOreSet.contains(ore);
   }

   public void toggleOre(OreType ore) {
      if (this.isOreSelected(ore)) {
         this.selectedOres.remove(ore.name());
      } else {
         this.selectedOres.add(ore.name());
      }

      this.rebuildCache();
      this.save();
   }

   public void selectAllOres() {
      this.selectedOres.clear();

      for (OreType ore : OreType.values()) {
         this.selectedOres.add(ore.name());
      }

      this.rebuildCache();
      this.save();
   }

   public void clearAllOres() {
      this.selectedOres.clear();
      this.rebuildCache();
      this.save();
   }

   public boolean addCustomBlock(String rawId) {
      String normalized = normalizeBlockId(rawId);
      Identifier id = Identifier.tryParse(normalized);
      if (id != null && Registries.BLOCK.containsId(id)) {
         this.customBlocks.add(id.toString());
         this.rebuildCache();
         this.save();
         return true;
      } else {
         return false;
      }
   }

   public boolean removeCustomBlock(String rawId) {
      String normalized = normalizeBlockId(rawId);
      boolean removed = this.customBlocks.remove(normalized);
      if (removed) {
         this.rebuildCache();
         this.save();
      }

      return removed;
   }

   public boolean isTargetOreBlock(Block block) {
      OreType ore = OreType.fromBlock(block);
      if (ore != null && this.isOreSelected(ore)) {
         return true;
      } else {
         if (this.cachedCustomBlocks == null) {
            this.rebuildCache();
         }

         return this.cachedCustomBlocks.contains(block);
      }
   }

   public String targetBlockLabel(Block block) {
      OreType ore = OreType.fromBlock(block);
      return ore != null ? ore.displayName() : block.getName().getString();
   }

   public Integer getSuggestedYForSelectedOres(boolean isNether) {
      if (this.cachedOreSet == null) {
         this.rebuildCache();
      }

      if (this.cachedOreSet.isEmpty()) {
         return null;
      } else {
         OreType[] priority = isNether
            ? new OreType[]{
               OreType.ANCIENT_DEBRIS,
               OreType.GOLD,
               OreType.QUARTZ,
               OreType.DIAMOND,
               OreType.EMERALD,
               OreType.IRON,
               OreType.LAPIS,
               OreType.REDSTONE,
               OreType.COPPER,
               OreType.COAL,
               OreType.AMETHYST,
               OreType.OBSIDIAN
            }
            : new OreType[]{
               OreType.DIAMOND,
               OreType.GOLD,
               OreType.EMERALD,
               OreType.IRON,
               OreType.LAPIS,
               OreType.REDSTONE,
               OreType.COPPER,
               OreType.COAL,
               OreType.AMETHYST,
               OreType.OBSIDIAN,
               OreType.ANCIENT_DEBRIS,
               OreType.QUARTZ
            };

         for (OreType ore : priority) {
            if (this.cachedOreSet.contains(ore)) {
               return ore.suggestedY(isNether);
            }
         }

         return null;
      }
   }

   public void setCustomStashChest(int x, int y, int z) {
      this.hasCustomStashChest = true;
      this.stashChestX = x;
      this.stashChestY = y;
      this.stashChestZ = z;
      this.save();
   }

   public void clearCustomStashChest() {
      this.hasCustomStashChest = false;
      this.save();
   }

   private static String normalizeBlockId(String raw) {
      String trimmed = raw == null ? "" : raw.trim().toLowerCase(Locale.ROOT);
      return !trimmed.isEmpty() && !trimmed.contains(":") ? "minecraft:" + trimmed : trimmed;
   }

   private static int clampInt(int v, int min, int max) {
      return Math.max(min, Math.min(max, v));
   }

   public static enum YMode {
      AUTO_ORE("Najlepsza dla rud"),
      CUSTOM("Moja"),
      START_Y("Gdzie stoję");

      public final String label;

      private YMode(String label) {
         this.label = label;
      }

      public AutoMinerConfig.YMode next() {
         AutoMinerConfig.YMode[] vals = values();
         return vals[(this.ordinal() + 1) % vals.length];
      }
   }
}
