package com.autominer;

import java.util.Locale;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.DrawContext;

/** Mały panel w prawym górnym rogu, widoczny podczas pracy. */
final class Hud {
   private static float shown;
   private static long last;

   private Hud() {
   }

   static void render(DrawContext ctx) {
      MinecraftClient client = MinecraftClient.getInstance();
      AutoMinerConfig cfg = AutoMinerClient.getConfig();
      long now = System.nanoTime();
      float dt = last == 0L ? 0.0F : Math.min(0.1F, (now - last) / 1.0E9F);
      last = now;
      if (client.player == null || client.options.hudHidden || !cfg.showHud || client.currentScreen instanceof AutoMinerScreen) {
         shown = 0.0F;
         return;
      }

      boolean busy = AutoMinerEngine.isRunning() || AutoMinerEngine.getState() == AutoMinerEngine.State.STASHING;
      shown = Math.clamp(shown + (busy ? dt : -dt) * 6.0F, 0.0F, 1.0F);
      if (shown <= 0.0F) {
         return;
      }

      AutoMinerEngine.State state = AutoMinerEngine.getState();
      String player = nearby(cfg);
      boolean danger = player != null && AutoMinerEngine.getNearestPlayerDist() <= cfg.playerDisconnectRadius + 20.0;
      OreType top = AutoMinerEngine.getTopStatOre(cfg);
      int items = AutoMinerEngine.getTotalOreItemsCollected(cfg);
      int w = 164;
      int h = 46 + (player != null ? 13 : 0);
      float ease = 1.0F - (1.0F - shown) * (1.0F - shown);
      int x = ctx.getScaledWindowWidth() - Math.round((w + 7) * ease);
      int y = 7;
      ctx.fill(x - 1, y - 1, x + w + 1, y + h + 1, Ui.EDGE);
      ctx.fill(x, y, x + w, y + h, 0xF027282F);
      ctx.fill(x, y, x + w, y + 1, danger ? Ui.LAVA : Ui.LIGHT);
      gauge(ctx, x + 6, y + 6, h - 12, client.player.getY());
      int tx = x + 17;
      int right = x + w - 7;
      Ui.text(ctx, AutoMinerScreen.sentence(state.label), Ui.Font.PIXEL, tx, y + 6, 0xFF000000 | state.color);
      Ui.right(ctx, "Y " + client.player.getBlockPos().getY(), Ui.Font.PIXEL, right, y + 6, Ui.BONE);
      String detail = AutoMinerEngine.getDetail();
      Ui.text(ctx, Ui.fit(detail.isEmpty() ? "Pracuję" : detail, Ui.Font.SMALL, right - tx), Ui.Font.SMALL, tx, y + 17, Ui.ASH);
      long ms = AutoMinerEngine.getSessionDurationMs();
      int ix = tx;
      if (top != null) {
         ctx.getMatrices().pushMatrix();
         ctx.getMatrices().translate(tx - 1, y + 28);
         ctx.getMatrices().scale(0.75F, 0.75F);
         ctx.drawItem(top.iconStack(), 0, 0);
         ctx.getMatrices().popMatrix();
         ix += 15;
      }

      String count = String.valueOf(items);
      Ui.text(ctx, count, Ui.Font.PIXEL, ix, y + 31, Ui.TORCH);
      Ui.text(ctx, AutoMinerEngine.formatPerHour(items, ms), Ui.Font.SMALL, ix + Ui.width(count, Ui.Font.PIXEL) + 5, y + 31, Ui.ASH);
      Ui.right(ctx, AutoMinerEngine.formatDuration(ms), Ui.Font.SMALL, right, y + 31, Ui.ASH);
      if (player != null) {
         Ui.text(ctx, Ui.fit(player, Ui.Font.SMALL, right - tx), Ui.Font.SMALL, tx, y + 44, danger ? Ui.LAVA : Ui.TORCH);
      }
   }

   /** Mały przekrój świata: żółta kreska to cel, jasna to gracz. */
   private static void gauge(DrawContext ctx, int x, int y, int h, double level) {
      MinecraftClient client = MinecraftClient.getInstance();
      boolean nether = client.world != null && client.world.getRegistryKey() == net.minecraft.world.World.NETHER;
      int low = nether ? 0 : -64;
      int high = nether ? 128 : 82;
      int grass = nether ? y : y + h * (high - 64) / (high - low);
      int deep = nether ? y + h : y + h * high / (high - low);
      ctx.fill(x, y, x + 5, grass, 0xFF8FBBEA);
      ctx.fill(x, grass, x + 5, deep, nether ? 0xFF6B3030 : 0xFF77777A);
      ctx.fill(x, deep, x + 5, y + h, 0xFF43444A);
      ctx.fill(x, grass, x + 5, grass + (nether ? 0 : 2), 0xFF6FA045);
      int goal = y + Math.clamp((int)((long)h * (high - AutoMinerEngine.getBaseY()) / (high - low)), 0, h - 1);
      int at = y + Math.clamp((int)(h * (high - level) / (high - low)), 0, h - 2);
      ctx.fill(x - 1, goal, x + 6, goal + 1, Ui.TORCH);
      ctx.fill(x - 1, at, x + 6, at + 2, Ui.BONE);
   }

   private static String nearby(AutoMinerConfig cfg) {
      String name = AutoMinerEngine.getNearestPlayerName();
      double dist = AutoMinerEngine.getNearestPlayerDist();
      if (!cfg.disconnectOnPlayer || name == null || dist > Math.max(90.0, cfg.playerDisconnectRadius + 35.0)) {
         return null;
      }

      return String.format(Locale.ROOT, "Gracz %s, %.0f m%s", name, dist, AutoMinerEngine.isNearestPlayerInvisible() ? " (niewidzialny)" : "");
   }
}
