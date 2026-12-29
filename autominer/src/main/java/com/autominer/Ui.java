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

/** Kolory, napisy i kształty wspólne dla okna i małego panelu w grze. */
final class Ui {
   static final int BG = 0xF2111318;
   static final int SIDE = 0xFF0B0C10;
   static final int CARD = 0xFF1A1D23;
   static final int FIELD = 0xFF0E1014;
   static final int LINE = 0xFF2E333E;
   static final int HOVER = 0xFF262A33;
   static final int TEXT = 0xFFECEDF0;
   static final int DIM = 0xFF9AA1AE;
   static final int GREEN = 0xFF5FD07F;
   static final int GREEN_DARK = 0xFF1B3325;
   static final int INK = 0xFF0C1F12;
   static final int AMBER = 0xFFF0B44C;
   static final int RED = 0xFFF26D6D;
   static final int RED_DARK = 0xFF331D20;

   enum Font {
      TEXT("text"), BOLD("bold"), SMALL("small"), TITLE("title"), BIG("big");

      final Style style;

      Font(String id) {
         this.style = Style.EMPTY.withFont(new StyleSpriteSource.Font(Identifier.of("autominer", id)));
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

   static void sprite(DrawContext ctx, String name, int x, int y, int w, int h, int color) {
      ctx.drawGuiTexture(RenderPipelines.GUI_TEXTURED, Identifier.of("autominer", name), x, y, w, h, color);
   }

   static void round(DrawContext ctx, int x, int y, int w, int h, int color) {
      sprite(ctx, "round", x, y, w, h, color);
   }

   static void round(DrawContext ctx, int x, int y, int w, int h, int fill, int line) {
      sprite(ctx, "round", x, y, w, h, fill);
      sprite(ctx, "round_line", x, y, w, h, line);
   }

   static void soft(DrawContext ctx, int x, int y, int w, int h, int color) {
      sprite(ctx, "soft", x, y, w, h, color);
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
