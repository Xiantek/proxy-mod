package com.autominer;

import java.util.HashMap;
import java.util.Map;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.gui.PlayerSkinDrawer;

/**
 * Przekrój świata z boku okna, zrobiony z bloków z gry. Pokazuje, gdzie jest gracz, na jakiej
 * wysokości pójdzie tunel i gdzie leżą rudy. Rudy i wysokość ustawia się tu kliknięciem.
 */
final class Shaft {
   static final int CELL = 16;
   private static final int SURFACE = 64;

   final Map<OreType, int[]> ores = new HashMap<>();
   int x, y, w, h;
   private boolean nether;
   private int low, high;
   /** Głowa zjeżdża od powierzchni, gdy okno się otwiera. */
   private float head = Float.NaN;

   void place(int x, int y, int w, int h, boolean nether) {
      this.x = x;
      this.y = y;
      this.w = w;
      this.h = h;
      this.nether = nether;
      this.low = nether ? 0 : -64;
      this.high = nether ? 128 : 82;
   }

   boolean has(double mx, double my) {
      return mx >= this.x && my >= this.y && mx < this.x + this.w && my < this.y + this.h;
   }

   int pixel(double level) {
      return this.y + (int)Math.round((this.high - level) * this.h / (this.high - this.low));
   }

   int level(double my) {
      int v = (int)Math.round(this.high - (my - this.y) * (this.high - this.low) / this.h);
      return Math.clamp(v, this.nether ? 5 : -59, this.nether ? 120 : 80);
   }

   void render(DrawContext ctx, AutoMinerConfig cfg, Integer target, int mx, int my, boolean live, float frame) {
      ctx.enableScissor(this.x, this.y, this.x + this.w, this.y + this.h);
      int ground = this.nether ? this.y : this.pixel(SURFACE);
      if (!this.nether) {
         ctx.fillGradient(this.x, this.y, this.x + this.w, ground, 0xFF6FA5E8, 0xFFC3DCF5);
      }

      int bottom = this.y + this.h;
      for (int row = 0; ground + row * CELL < bottom; row++) {
         int ty = ground + row * CELL;
         for (int col = 0; col * CELL < this.w; col++) {
            Ui.block(ctx, this.rock(row, col, this.high - (double)(ty + 8 - this.y) * (this.high - this.low) / this.h), this.x + col * CELL, ty, 0xFFC4C4C4);
         }
      }

      for (int col = 0; col * CELL < this.w; col++) {
         Ui.block(ctx, "bedrock", this.x + col * CELL, bottom - 10, 0xFFB0B0B0);
      }

      ctx.fillGradient(this.x, ground + CELL, this.x + this.w, bottom, 0x00000000, 0x8C000000);
      this.tunnel(ctx, ground, target);
      this.veins(ctx, cfg, mx, my, live);
      this.miner(ctx, ground, frame);
      if (live && this.has(mx, my) && this.oreAt(mx, my) == null) {
         String text = "Y " + this.level(my);
         ctx.fill(this.x, my, this.x + this.w, my + 1, 0xC0F3EEE1);
         int tw = Ui.width(text, Ui.Font.PIXEL) + 6;
         int ty = Math.clamp(my - 13, this.y + 1, bottom - 13);
         ctx.fill(this.x + 2, ty, this.x + 2 + tw, ty + 12, Ui.EDGE);
         Ui.text(ctx, text, Ui.Font.PIXEL, this.x + 5, ty + 2, Ui.BONE);
      }

      ctx.disableScissor();
   }

   private String rock(int row, int col, double level) {
      int noise = (row * 73 + col * 151 + row * col * 31) % 17;
      if (this.nether) {
         return "netherrack";
      } else if (row == 0) {
         return "grass_block_side";
      } else if (row <= 1 || row == 2 && noise % 5 == 0) {
         return "dirt";
      } else if (level < -4 || level < 9 && noise % 2 == 0) {
         return noise == 5 ? "tuff" : "deepslate";
      } else {
         return noise == 7 ? "andesite" : "stone";
      }
   }

   private int shaftX() {
      return this.x + 2 * CELL;
   }

   private int tunnelY(int target) {
      return Math.clamp(this.pixel(target) - 8, this.y + 2, this.y + this.h - CELL - 8);
   }

   private void tunnel(DrawContext ctx, int ground, Integer target) {
      int sx = this.shaftX();
      if (target == null) {
         return;
      }

      int ty = this.tunnelY(target);
      int from = Math.min(ground, ty);
      int wall = 0xFF3A3A3E;
      ctx.enableScissor(sx, from, sx + CELL, Math.max(ground, ty) + CELL);
      for (int py = from; py < Math.max(ground, ty) + CELL; py += CELL) {
         Ui.block(ctx, "cobbled_deepslate", sx, py, wall);
         Ui.block(ctx, "ladder", sx, py, 0xFFB9B9B9);
      }

      ctx.disableScissor();
      Ui.block(ctx, "cobbled_deepslate", sx + CELL, ty, wall);
      Ui.block(ctx, "cobbled_deepslate", sx + 2 * CELL, ty, wall);
      Ui.glow(ctx, sx + 2 * CELL, ty + 8, 34, 0x70FFB638);
      Ui.center(ctx, String.valueOf(target), Ui.Font.PIXEL, sx + 2 * CELL, ty + 4, Ui.TORCH);
   }

   private void veins(DrawContext ctx, AutoMinerConfig cfg, int mx, int my, boolean live) {
      this.ores.clear();
      Map<Integer, Integer> row = new HashMap<>();
      int[] order = this.w >= 6 * CELL ? new int[]{5, 0, 1} : new int[]{0, 1, 4};
      for (OreType ore : OreType.values()) {
         boolean here = ore == OreType.ANCIENT_DEBRIS || ore == OreType.QUARTZ;
         if (this.nether ? !here && ore != OreType.GOLD : here) {
            continue;
         }

         int level = ore.suggestedY(this.nether);
         int slot = order[row.merge(level / 12, 1, Integer::sum) - 1];
         int ox = this.x + slot * CELL;
         int oy = this.tunnelY(level);
         this.ores.put(ore, new int[]{ox, oy});
         boolean on = cfg.isOreSelected(ore);
         boolean over = live && mx >= ox && my >= oy && mx < ox + CELL && my < oy + CELL;
         Ui.block(ctx, ore.texture(this.nether), ox, oy, on ? 0xFFFFFFFF : over ? 0xFFCCCCCC : 0xFF979797);
         if (on || over) {
            Ui.outline(ctx, ox, oy, CELL, CELL, on ? Ui.TORCH : Ui.BONE);
         }
      }
   }

   OreType oreAt(double mx, double my) {
      for (Map.Entry<OreType, int[]> e : this.ores.entrySet()) {
         int[] p = e.getValue();
         if (mx >= p[0] && my >= p[1] && mx < p[0] + CELL && my < p[1] + CELL) {
            return e.getKey();
         }
      }

      return null;
   }

   private void miner(DrawContext ctx, int ground, float frame) {
      MinecraftClient client = MinecraftClient.getInstance();
      if (client.player == null) {
         return;
      }

      float goal = Math.clamp(this.pixel(client.player.getY()) - 8, this.y + 2, this.y + this.h - CELL - 8);
      if (Float.isNaN(this.head)) {
         this.head = ground - CELL;
      }

      this.head += (goal - this.head) * (1.0F - (float)Math.exp(-frame * 6.0F));
      int hx = this.shaftX() + 2;
      int hy = Math.round(this.head) + 2;
      ctx.fill(hx - 1, hy - 1, hx + 13, hy + 13, Ui.EDGE);
      PlayerSkinDrawer.draw(ctx, client.player.getSkin(), hx, hy, 12);
   }
}
