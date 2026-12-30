package com.autominer;

import java.util.Set;
import net.minecraft.block.Block;
import net.minecraft.block.Blocks;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.item.Items;

public enum OreType {
   DIAMOND("Diamenty", -10690049, true, -54, -54, Items.DIAMOND, Blocks.DIAMOND_ORE, Blocks.DEEPSLATE_DIAMOND_ORE),
   ANCIENT_DEBRIS("Netheryt", -4160260, false, 15, 15, Items.ANCIENT_DEBRIS, Blocks.ANCIENT_DEBRIS),
   EMERALD("Szmaragdy", -13315175, false, 48, 48, Items.EMERALD, Blocks.EMERALD_ORE, Blocks.DEEPSLATE_EMERALD_ORE),
   GOLD("Złoto", -340971, false, -16, 15, Items.GOLD_INGOT, Blocks.GOLD_ORE, Blocks.DEEPSLATE_GOLD_ORE, Blocks.NETHER_GOLD_ORE),
   IRON("Żelazo", -1906448, false, 16, 16, Items.IRON_INGOT, Blocks.IRON_ORE, Blocks.DEEPSLATE_IRON_ORE),
   REDSTONE("Redstone", -495247, false, -54, -54, Items.REDSTONE, Blocks.REDSTONE_ORE, Blocks.DEEPSLATE_REDSTONE_ORE),
   LAPIS("Lapis", -10443270, false, 0, 0, Items.LAPIS_LAZULI, Blocks.LAPIS_ORE, Blocks.DEEPSLATE_LAPIS_ORE),
   COAL("Węgiel", -7035976, false, 48, 48, Items.COAL, Blocks.COAL_ORE, Blocks.DEEPSLATE_COAL_ORE),
   COPPER("Miedź", -290244, false, 48, 48, Items.COPPER_INGOT, Blocks.COPPER_ORE, Blocks.DEEPSLATE_COPPER_ORE),
   QUARTZ("Kwarc", -460036, false, 64, 64, Items.QUARTZ, Blocks.NETHER_QUARTZ_ORE),
   AMETHYST("Ametyst", -5796870, false, 0, 0, Items.AMETHYST_SHARD, Blocks.AMETHYST_CLUSTER, Blocks.AMETHYST_BLOCK),
   OBSIDIAN("Obsydian", -8286984, false, -54, -54, Items.OBSIDIAN, Blocks.OBSIDIAN, Blocks.CRYING_OBSIDIAN);

   private final String displayName;
   private final int accentColor;
   private final boolean defaultEnabled;
   private final int overworldY;
   private final int netherY;
   private final Item iconItem;
   private final Set<Block> blocks;

   private OreType(String displayName, int accentColor, boolean defaultEnabled, int overworldY, int netherY, Item iconItem, Block... blocks) {
      this.displayName = displayName;
      this.accentColor = accentColor;
      this.defaultEnabled = defaultEnabled;
      this.overworldY = overworldY;
      this.netherY = netherY;
      this.iconItem = iconItem;
      this.blocks = Set.of(blocks);
   }

   public ItemStack iconStack() {
      return new ItemStack(this.iconItem);
   }

   /** Tekstura bloku tej rudy, pasująca do skały na jej wysokości. */
   String texture(boolean isNether) {
      return switch (this) {
         case ANCIENT_DEBRIS -> "ancient_debris_side";
         case QUARTZ -> "nether_quartz_ore";
         case AMETHYST -> "amethyst_block";
         case OBSIDIAN -> "obsidian";
         case GOLD -> isNether ? "nether_gold_ore" : "deepslate_gold_ore";
         default -> (this.overworldY <= 0 ? "deepslate_" : "") + this.name().toLowerCase(java.util.Locale.ROOT) + "_ore";
      };
   }

   public int suggestedY(boolean isNether) {
      return isNether ? this.netherY : this.overworldY;
   }

   public String displayName() {
      return this.displayName;
   }

   public int accentColor() {
      return this.accentColor;
   }

   public boolean defaultEnabled() {
      return this.defaultEnabled;
   }

   public boolean matches(Block block) {
      return this.blocks.contains(block);
   }

   public static OreType fromBlock(Block block) {
      for (OreType ore : values()) {
         if (ore.blocks.contains(block)) {
            return ore;
         }
      }

      return null;
   }
}
