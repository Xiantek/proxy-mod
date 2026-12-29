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
      int w = 172;
      int h = 48 + (player != null ? 13 : 0);
      float ease = 1.0F - (1.0F - shown) * (1.0F - shown);
      int x = ctx.getScaledWindowWidth() - Math.round((w + 8) * ease);
      int y = 8;
      Ui.round(ctx, x, y, w, h, Ui.BG, danger ? Ui.RED : Ui.LINE);
      Ui.sprite(ctx, "dot", x + 9, y + 9, 6, 6, 0xFF000000 | state.color);
      Ui.text(ctx, state.label, Ui.Font.BOLD, x + 20, y + 7, Ui.TEXT);
      Ui.right(ctx, "Y " + client.player.getBlockPos().getY() + " / " + AutoMinerEngine.getBaseY(), Ui.Font.SMALL, x + w - 9, y + 8, Ui.DIM);
      String detail = AutoMinerEngine.getDetail();
      Ui.text(ctx, Ui.fit(detail.isEmpty() ? "Pracuję" : detail, Ui.Font.SMALL, w - 18), Ui.Font.SMALL, x + 9, y + 20, Ui.DIM);
      long ms = AutoMinerEngine.getSessionDurationMs();
      if (top != null) {
         ctx.getMatrices().pushMatrix();
         ctx.getMatrices().translate(x + 9, y + 32);
         ctx.getMatrices().scale(0.65F, 0.65F);
         ctx.drawItem(top.iconStack(), 0, 0);
         ctx.getMatrices().popMatrix();
      }

      Ui.text(ctx, items + " szt.  " + AutoMinerEngine.formatPerHour(items, ms), Ui.Font.BOLD, x + 23, y + 33, Ui.TEXT);
      Ui.right(ctx, AutoMinerEngine.formatDuration(ms), Ui.Font.SMALL, x + w - 9, y + 34, Ui.DIM);
      if (player != null) {
         Ui.text(ctx, Ui.fit(player, Ui.Font.SMALL, w - 18), Ui.Font.SMALL, x + 9, y + 47, danger ? Ui.RED : Ui.AMBER);
      }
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
