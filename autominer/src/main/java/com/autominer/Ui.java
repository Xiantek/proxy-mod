package com.autominer;

import net.minecraft.client.MinecraftClient;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.gl.RenderPipelines;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.text.MutableText;
import net.minecraft.text.Style;
import net.minecraft.text.StyleSpriteSource;
import net.minecraft.text.Text;
import net.minecraft.util.Identifier;

/** Kolory, napisy i kształty wspólne dla okna i małego panelu w grze. Kanty są proste jak bloki. */
final class Ui {
   /** Łupek: tło okna, wgłębienie i półka. */
   static final int ROCK = 0xFF27282F;
   static final int WELL = 0xFF1B1C21;
   static final int LEDGE = 0xFF383A44;
   static final int LIGHT = 0xFF4B4E5B;
   static final int EDGE = 0xFF0C0C0F;
   static final int BONE = 0xFFF3EEE1;
   static final int ASH = 0xFFABA99F;
   /** Światło pochodni: wszystko, co włączone i wybrane. */
   static final int TORCH = 0xFFFFB638;
   static final int TORCH_DARK = 0xFFB4700F;
   static final int INK = 0xFF2C1A02;
   static final int LAVA = 0xFFFF7552;
   static final int LAVA_FILL = 0xFFB93A22;
   static final int LAVA_DARK = 0xFF74200F;

   enum Font {
      TEXT("autominer", "text"), BOLD("autominer", "bold"), SMALL("autominer", "small"),
      /** Pismo z gry: nagłówki i liczby. */
      PIXEL("minecraft", "default");

      final Style style;

      Font(String space, String id) {
         this.style = Style.EMPTY.withFont(new StyleSpriteSource.Font(Identifier.of(space, id)));
      }
   }

   private Ui() {
   }

   private static TextRenderer renderer() {
      return MinecraftClient.getInstance().textRenderer;
   }

   static MutableText styled(String text, Font font) {
      return Text.literal(text).setStyle(font.style);
   }

   static int width(String text, Font font) {
      return renderer().getWidth(styled(text, font));
   }

   static void text(DrawContext ctx, String text, Font font, int x, int y, int color) {
      ctx.drawText(renderer(), styled(text, font), x, y, color, false);
   }

   static void right(DrawContext ctx, String text, Font font, int right, int y, int color) {
      text(ctx, text, font, right - width(text, font), y, color);
   }

   static void center(DrawContext ctx, String text, Font font, int middle, int y, int color) {
      text(ctx, text, font, middle - width(text, font) / 2, y, color);
   }

   /** Pismo z gry w podwójnym rozmiarze. */
   static void large(DrawContext ctx, String text, int x, int y, int color) {
      ctx.getMatrices().pushMatrix();
      ctx.getMatrices().translate(x, y);
      ctx.getMatrices().scale(2.0F, 2.0F);
      text(ctx, text, Font.PIXEL, 0, 0, color);
      ctx.getMatrices().popMatrix();
   }

   /** Skraca napis, który się nie mieści. */
   static String fit(String text, Font font, int width) {
      if (width(text, font) <= width) {
         return text;
      }

      int end = text.length();
      while (end > 0 && width(text.substring(0, end) + "…", font) > width) {
         end--;
      }

      return text.substring(0, end).stripTrailing() + "…";
   }

   /** Tekstura bloku z gry, także z paczki zasobów gracza. */
   static void block(DrawContext ctx, String name, int x, int y, int color) {
      ctx.drawTexture(RenderPipelines.GUI_TEXTURED, Identifier.ofVanilla("textures/block/" + name + ".png"), x, y, 0.0F, 0.0F, 16, 16, 16, 16, color);
   }

   static void vanilla(DrawContext ctx, String sprite, int x, int y, int w, int h, int color) {
      ctx.drawGuiTexture(RenderPipelines.GUI_TEXTURED, Identifier.ofVanilla(sprite), x, y, w, h, color);
   }

   static void glow(DrawContext ctx, int middleX, int middleY, int radius, int color) {
      ctx.drawGuiTexture(RenderPipelines.GUI_TEXTURED, Identifier.of("autominer", "glow"), middleX - radius, middleY - radius, radius * 2, radius * 2, color);
   }

   static void outline(DrawContext ctx, int x, int y, int w, int h, int color) {
      ctx.fill(x, y, x + w, y + 1, color);
      ctx.fill(x, y + h - 1, x + w, y + h, color);
      ctx.fill(x, y + 1, x + 1, y + h - 1, color);
      ctx.fill(x + w - 1, y + 1, x + w, y + h - 1, color);
   }

   /** Płyta wystająca z tła: jasna krawędź u góry, ciemna na dole. */
   static void slab(DrawContext ctx, int x, int y, int w, int h, int fill, int top, int bottom) {
      ctx.fill(x, y, x + w, y + h, fill);
      ctx.fill(x, y, x + w, y + 1, top);
      ctx.fill(x, y + h - 2, x + w, y + h, bottom);
   }

   /** Wgłębienie, w którym coś się wpisuje albo przesuwa. */
   static void well(DrawContext ctx, int x, int y, int w, int h) {
      ctx.fill(x, y, x + w, y + h, WELL);
      ctx.fill(x, y, x + w, y + 1, EDGE);
      ctx.fill(x, y + h - 1, x + w, y + h, LEDGE);
   }

   static int mix(int a, int b, float t) {
      int out = 0;
      for (int shift = 0; shift < 32; shift += 8) {
         int from = a >>> shift & 255;
         int to = b >>> shift & 255;
         out |= Math.round(from + (to - from) * t) << shift;
      }

      return out;
   }
}
