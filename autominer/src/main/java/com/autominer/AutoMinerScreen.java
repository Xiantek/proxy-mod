package com.autominer;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Consumer;
import java.util.function.IntConsumer;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.Click;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.gui.cursor.StandardCursors;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.gui.widget.TextFieldWidget;
import net.minecraft.client.input.KeyInput;
import net.minecraft.client.sound.PositionedSoundInstance;
import net.minecraft.sound.SoundEvents;
import net.minecraft.text.Text;
import net.minecraft.world.World;
import org.lwjgl.glfw.GLFW;

/**
 * Okno ustawień. Rysuje się od nowa w każdej klatce, a przy okazji zapisuje, co gdzie leży,
 * żeby kliknięcie trafiło w to samo miejsce, które widać.
 */
public class AutoMinerScreen extends Screen {
   private enum Tab {
      ORES("Rudy", "ore"), HEIGHT("Wysokość", "height"), HOMES("Domy", "home"), AUTO("Automatyka", "auto"), SAFETY("Ochrona", "shield"), STATS("Statystyki", "stats");

      final String label;
      final String icon;

      Tab(String label, String icon) {
         this.label = label;
         this.icon = icon;
      }
   }

   private record Hit(int x, int y, int w, int h, IntConsumer press, IntConsumer wheel, boolean content) {
      boolean has(double mx, double my) {
         return mx >= x && my >= y && mx < x + w && my < y + h;
      }
   }

   private static final int GAP = 4;
   private static final int LOW = -59;
   private static final int HIGH = 100;
   /** Po ponownym otwarciu okno wraca tam, gdzie było. */
   private static Tab tab = Tab.ORES;

   private final List<Hit> hits = new ArrayList<>();
   private final Map<String, Float> fades = new HashMap<>();
   private final Map<String, TextFieldWidget> fields = new HashMap<>();
   private AutoMinerConfig cfg;
   private int left, top, panelW, panelH;
   private int cx, cy, cw, viewTop, viewBottom;
   private int mouseX, mouseY;
   private float scroll, scrollTo;
   private int maxScroll;
   private boolean dragLevel;
   /** Rysuje się część przewijana, a nie rama okna. */
   private boolean inside;
   private String message = "";
   private boolean good;
   private long messageUntil;
   private long lastNanos;
   private float frame;

   public AutoMinerScreen() {
      super(Text.literal("AutoMiner"));
   }

   @Override
   protected void init() {
      this.cfg = AutoMinerClient.getConfig();
      this.panelW = Math.min(480, this.width - 12);
      this.panelH = Math.min(300, this.height - 12);
      this.left = (this.width - this.panelW) / 2;
      this.top = (this.height - this.panelH) / 2;
      Map<String, String> old = new HashMap<>();
      this.fields.forEach((k, f) -> old.put(k, f.getText()));
      this.fields.clear();
      this.field("block", "np. ancient_debris", old.getOrDefault("block", ""), 64, t -> {});
      this.field("command", "np. p dom", this.cfg.baseTpCommand, 100, t -> this.cfg.baseTpCommand = t);
      this.field("shaftX", "x", String.valueOf(this.cfg.shaftX), 9, t -> this.cfg.shaftX = number(t, this.cfg.shaftX));
      this.field("shaftZ", "z", String.valueOf(this.cfg.shaftZ), 9, t -> this.cfg.shaftZ = number(t, this.cfg.shaftZ));
   }

   private void field(String id, String hint, String value, int max, Consumer<String> changed) {
      TextFieldWidget f = new TextFieldWidget(this.textRenderer, 0, 0, 100, 12, Text.literal(hint));
      f.setDrawsBackground(false);
      f.setMaxLength(max);
      f.setEditableColor(Ui.TEXT);
      f.setPlaceholder(Ui.styled(hint, Ui.Font.TEXT).withColor(0x6C7380));
      f.setText(value);
      f.setChangedListener(changed);
      f.setVisible(false);
      this.fields.put(id, this.addSelectableChild(f));
   }

   private static int number(String text, int old) {
      try {
         return Integer.parseInt(text.trim());
      } catch (NumberFormatException e) {
         return old;
      }
   }

   private void change(Runnable what) {
      what.run();
      this.cfg.save();
      AutoMinerEngine.refreshTargetY(this.client);
   }

   private void toast(String text) {
      this.good = !text.startsWith("§c");
      this.message = text.replaceAll("§.", "");
      this.messageUntil = System.currentTimeMillis() + 5000L;
   }

   @Override
   public void removed() {
      this.cfg.save();
   }

   @Override
   public boolean shouldPause() {
      return false;
   }

   @Override
   public void renderBackground(DrawContext ctx, int mx, int my, float delta) {
      ctx.fill(0, 0, this.width, this.height, 0x80000000);
   }

   // ---- rysowanie ----

   @Override
   public void render(DrawContext ctx, int mx, int my, float delta) {
      long now = System.nanoTime();
      this.frame = this.lastNanos == 0L ? 0.0F : Math.min(0.1F, (now - this.lastNanos) / 1.0E9F);
      this.lastNanos = now;
      this.mouseX = mx;
      this.mouseY = my;
      this.hits.clear();
      this.inside = false;
      this.fields.values().forEach(f -> f.setVisible(false));
      Ui.round(ctx, this.left - 1, this.top - 1, this.panelW + 2, this.panelH + 2, Ui.BG, Ui.LINE);
      int side = 104;
      this.side(ctx, side);
      this.cx = this.left + side + 10;
      this.cw = this.panelW - side - 20;
      this.header(ctx);
      this.viewTop = this.top + 32;
      this.viewBottom = this.top + this.panelH - 8;
      this.scrollTo = Math.clamp(this.scrollTo, 0, this.maxScroll);
      this.scroll += (this.scrollTo - this.scroll) * (1.0F - (float)Math.exp(-this.frame * 18.0F));
      this.cy = this.viewTop - Math.round(this.scroll);
      int start = this.cy;
      this.inside = true;
      ctx.enableScissor(this.cx - 2, this.viewTop, this.cx + this.cw + 6, this.viewBottom);
      switch (tab) {
         case ORES -> this.ores(ctx);
         case HEIGHT -> this.height(ctx);
         case HOMES -> this.homes(ctx);
         case AUTO -> this.auto(ctx);
         case SAFETY -> this.safety(ctx);
         case STATS -> this.stats(ctx);
      }

      ctx.disableScissor();
      this.inside = false;
      int full = this.cy - start;
      int view = this.viewBottom - this.viewTop;
      this.maxScroll = Math.max(0, full - view);
      if (this.maxScroll > 0) {
         int bar = Math.max(16, view * view / full);
         int at = this.viewTop + Math.round((view - bar) * this.scroll / this.maxScroll);
         ctx.fill(this.left + this.panelW - 6, at, this.left + this.panelW - 4, at + bar, 0xFF3B414E);
      }

      this.message(ctx);
      Hit hover = this.under(mx, my);
      if (hover != null) {
         ctx.setCursor(StandardCursors.POINTING_HAND);
      }
   }

   private void side(DrawContext ctx, int w) {
      Ui.round(ctx, this.left, this.top, w, this.panelH, Ui.SIDE);
      Ui.sprite(ctx, "logo", this.left + 9, this.top + 8, 18, 18, -1);
      Ui.text(ctx, "AutoMiner", Ui.Font.BOLD, this.left + 32, this.top + 9, Ui.TEXT);
      Ui.text(ctx, "3.2", Ui.Font.SMALL, this.left + 32, this.top + 19, Ui.DIM);
      int bottom = this.top + this.panelH - 62;
      int row = Math.min(26, (bottom - this.top - 36) / Tab.values().length);
      int y = this.top + 36;
      for (Tab t : Tab.values()) {
         boolean on = t == tab;
         int x = this.left + 6;
         boolean over = this.over(x, y, w - 12, row - 3);
         float f = this.fade("tab" + t, on ? 1.0F : over ? 0.5F : 0.0F);
         if (f > 0.01F) {
            Ui.round(ctx, x, y, w - 12, row - 3, Ui.mix(Ui.SIDE, Ui.HOVER, f));
         }

         int color = Ui.mix(Ui.DIM, on ? Ui.GREEN : Ui.TEXT, f);
         Ui.sprite(ctx, "icon_" + t.icon, x + 6, y + (row - 3) / 2 - 5, 10, 10, color);
         Ui.text(ctx, t.label, on ? Ui.Font.BOLD : Ui.Font.TEXT, x + 21, y + (row - 3) / 2 - 4, on ? Ui.TEXT : color);
         this.hit(x, y, w - 12, row - 3, () -> {
            tab = t;
            this.scroll = this.scrollTo = 0.0F;
            this.setFocused(null);
         });
         y += row;
      }

      boolean running = AutoMinerEngine.isRunning();
      AutoMinerEngine.State state = AutoMinerEngine.getState();
      boolean busy = running || state == AutoMinerEngine.State.STASHING;
      int sy = this.top + this.panelH - 54;
      Ui.sprite(ctx, "dot", this.left + 10, sy + 2, 5, 5, busy ? 0xFF000000 | state.color : 0xFF6C7380);
      Ui.text(ctx, busy ? state.label : "Wyłączony", Ui.Font.SMALL, this.left + 19, sy, busy ? Ui.TEXT : Ui.DIM);
      String detail = busy ? AutoMinerEngine.getDetail() : "Klawisz " + AutoMinerClient.toggleKeyName();
      Ui.text(ctx, Ui.fit(detail, Ui.Font.SMALL, w - 20), Ui.Font.SMALL, this.left + 10, sy + 10, Ui.DIM);
      this.button(ctx, this.left + 6, this.top + this.panelH - 29, w - 12, 23, running ? "Zatrzymaj" : "Zacznij kopać", running ? Look.DANGER : Look.MAIN, () -> {
         MinecraftClient c = this.client;
         boolean start = !AutoMinerEngine.isRunning();
         if (start) {
            // Najpierw zamyka okno, bo kopanie czeka, dopóki jest otwarte.
            this.close();
         }

         AutoMinerEngine.toggle(c);
      });
   }

   private void header(DrawContext ctx) {
      String title = switch (tab) {
         case ORES -> "Co kopać";
         case HEIGHT -> "Na jakiej wysokości";
         case HOMES -> "Domy i skrzynka";
         case AUTO -> "Automatyka";
         case SAFETY -> "Ochrona";
         case STATS -> "Statystyki";
      };
      Ui.text(ctx, title, Ui.Font.TITLE, this.cx, this.top + 11, Ui.TEXT);
      int x = this.left + this.panelW - 24;
      boolean over = this.over(x, this.top + 8, 16, 16);
      if (over) {
         Ui.round(ctx, x, this.top + 8, 16, 16, Ui.HOVER);
      }

      Ui.sprite(ctx, "icon_close", x + 4, this.top + 12, 8, 8, over ? Ui.TEXT : Ui.DIM);
      this.hit(x, this.top + 8, 16, 16, this::close);
   }

   private void message(DrawContext ctx) {
      long left = this.messageUntil - System.currentTimeMillis();
      if (left <= 0L) {
         return;
      }

      String text = Ui.fit(this.message, Ui.Font.TEXT, this.cw - 20);
      int w = Ui.width(text, Ui.Font.TEXT) + 20;
      int x = this.cx + (this.cw - w) / 2;
      int y = this.top + this.panelH - 30 + (int)Math.max(0L, 6L - left / 30L);
      Ui.round(ctx, x, y, w, 20, this.good ? Ui.GREEN_DARK : Ui.RED_DARK, this.good ? Ui.GREEN : Ui.RED);
      Ui.text(ctx, text, Ui.Font.TEXT, x + 10, y + 6, Ui.TEXT);
   }

   // ---- zakładki ----

   private void ores(DrawContext ctx) {
      int columns = this.cw >= 320 ? 4 : 3;
      int w = (this.cw - GAP * (columns - 1)) / columns;
      int h = 30;
      OreType[] all = OreType.values();
      boolean nether = this.nether();
      for (int i = 0; i < all.length; i++) {
         OreType ore = all[i];
         int x = this.cx + i % columns * (w + GAP);
         int y = this.cy + i / columns * (h + GAP);
         boolean on = this.cfg.isOreSelected(ore);
         float f = this.fade("ore" + ore, on ? 1.0F : 0.0F);
         float over = this.fade("oreh" + ore, this.over(x, y, w, h) ? 1.0F : 0.0F);
         Ui.round(ctx, x, y, w, h, Ui.mix(Ui.mix(Ui.CARD, Ui.HOVER, over), Ui.GREEN_DARK, f), Ui.mix(Ui.LINE, Ui.GREEN, f));
         ctx.drawItem(ore.iconStack(), x + 7, y + 7);
         Ui.text(ctx, Ui.fit(ore.displayName(), Ui.Font.BOLD, w - 32), Ui.Font.BOLD, x + 28, y + 6, on ? Ui.TEXT : Ui.DIM);
         Ui.text(ctx, "Y " + ore.suggestedY(nether), Ui.Font.SMALL, x + 28, y + 17, Ui.DIM);
         this.hit(x, y, w, h, () -> this.change(() -> this.cfg.toggleOre(ore)));
      }

      this.cy += (all.length + columns - 1) / columns * (h + GAP);
      int bw = this.button(ctx, this.cx, this.cy, 0, 18, "Wszystkie", Look.PLAIN, () -> this.change(this.cfg::selectAllOres));
      this.button(ctx, this.cx + bw + GAP, this.cy, 0, 18, "Wyczyść", Look.PLAIN, () -> this.change(this.cfg::clearAllOres));
      this.cy += 26;
      this.caption(ctx, "Własne bloki (nazwa z gry po angielsku)");
      int add = 44;
      this.input(ctx, "block", this.cx, this.cy, this.cw - add - GAP);
      this.button(ctx, this.cx + this.cw - add, this.cy, add, 18, "Dodaj", Look.SOFT, this::addBlock);
      this.cy += 22;
      int x = this.cx;
      for (String id : List.copyOf(this.cfg.customBlocks)) {
         String name = id.replace("minecraft:", "") + "  ×";
         int width = Ui.width(name, Ui.Font.TEXT) + 14;
         if (x > this.cx && x + width > this.cx + this.cw) {
            x = this.cx;
            this.cy += 20;
         }

         this.button(ctx, x, this.cy, width, 17, name, Look.SOFT, () -> this.change(() -> this.cfg.removeCustomBlock(id)));
         x += width + GAP;
      }

      this.cy += this.cfg.customBlocks.isEmpty() ? 0 : 20;
   }

   private void addBlock() {
      TextFieldWidget f = this.fields.get("block");
      String id = f.getText().trim();
      if (id.isEmpty()) {
         return;
      }

      if (this.cfg.addCustomBlock(id.replace(' ', '_'))) {
         f.setText("");
      } else {
         this.toast("§cNie ma bloku „" + id + "”");
      }
   }

   private void height(DrawContext ctx) {
      String[] names = new String[AutoMinerConfig.YMode.values().length];
      for (AutoMinerConfig.YMode m : AutoMinerConfig.YMode.values()) {
         names[m.ordinal()] = m.label;
      }

      this.segments(ctx, "ymode", names, this.cfg.yMode.ordinal(), i -> this.change(() -> this.cfg.yMode = AutoMinerConfig.YMode.values()[i]));
      Integer best = this.cfg.getSuggestedYForSelectedOres(this.nether());
      Integer now = switch (this.cfg.yMode) {
         case AUTO_ORE -> best;
         case CUSTOM -> Integer.valueOf(this.cfg.customTargetY);
         case START_Y -> null;
      };
      this.levels(ctx, now);
      this.hint(ctx, switch (this.cfg.yMode) {
         case AUTO_ORE -> best == null ? "Zaznacz rudę, żeby mod sam wybrał wysokość." : "Postać sama zejdzie po schodkach na Y " + best + ".";
         case CUSTOM -> "Kliknij kratkę na pasku. Postać sama tam zejdzie albo wejdzie.";
         case START_Y -> "Tunel pójdzie na tej wysokości, na której zaczniesz.";
      });
      if (this.cfg.yMode == AutoMinerConfig.YMode.CUSTOM) {
         this.stepper(ctx, "Dokładnie Y", null, this.cfg.customTargetY, "", LOW, 250, v -> this.cfg.customTargetY = v);
      }

      this.cy += 4;
      this.stepper(ctx, "Zasięg szukania rud", "Z tylu bloków podchodzi do rudy", this.cfg.oreScanRadius, "", 1, 8, v -> this.cfg.oreScanRadius = v);
      this.hint(ctx, "Kierunek tunelu to strona, w którą patrzysz przy starcie.");
   }

   /** Przekrój świata: każda kolumna to jedna kratka wysokości. */
   private void levels(DrawContext ctx, Integer now) {
      int y = this.cy + 14;
      int h = 34;
      int count = HIGH - LOW + 1;
      double step = (double)this.cw / count;
      for (int v = LOW; v <= HIGH; v++) {
         int base = v < 0 ? 0xFF343640 : v < 60 ? 0xFF4D515B : 0xFF5A4633;
         ctx.fill(this.levelX(v, step), y, this.levelX(v + 1, step), y + h, (v & 1) == 0 ? base : Ui.mix(base, 0xFF000000, 0.14F));
      }

      for (int v = -40; v <= 80; v += 20) {
         Ui.center(ctx, String.valueOf(v), Ui.Font.SMALL, this.levelX(v, step), y + h + 3, Ui.DIM);
      }

      Ui.text(ctx, String.valueOf(LOW), Ui.Font.SMALL, this.cx, y + h + 3, Ui.DIM);
      Ui.right(ctx, String.valueOf(HIGH), Ui.Font.SMALL, this.cx + this.cw, y + h + 3, Ui.DIM);
      List<Integer> used = new ArrayList<>();
      boolean nether = this.nether();
      for (OreType ore : OreType.values()) {
         if (this.cfg.isOreSelected(ore)) {
            int v = ore.suggestedY(nether);
            long row = Math.min(2L, used.stream().filter(u -> Math.abs(u - v) < 4).count());
            used.add(v);
            ctx.getMatrices().pushMatrix();
            ctx.getMatrices().translate(this.levelX(v, step) - 5, y + h - 11 - row * 11);
            ctx.getMatrices().scale(0.65F, 0.65F);
            ctx.drawItem(ore.iconStack(), 0, 0);
            ctx.getMatrices().popMatrix();
         }
      }

      boolean over = this.over(this.cx, y, this.cw, h);
      int under = Math.clamp(LOW + (int)((this.mouseX - this.cx) / step), LOW, HIGH);
      if (over) {
         this.mark(ctx, under, step, y, h, Ui.TEXT, now == null || Math.abs(this.levelX(now, step) - this.mouseX) > 34);
      }

      if (now != null) {
         this.mark(ctx, Math.clamp(now, LOW, HIGH), step, y, h, Ui.GREEN, true);
      }

      this.hit(this.cx, y, this.cw, h, () -> {
         this.dragLevel = true;
         this.pickLevel(this.mouseX);
      });
      this.cy = y + h + 16;
   }

   private int levelX(int v, double step) {
      return this.cx + (int)Math.round((v - LOW) * step);
   }

   private void mark(DrawContext ctx, int v, double step, int y, int h, int color, boolean label) {
      int x = this.levelX(v, step);
      ctx.fill(x, y - 2, x + 2, y + h, color);
      if (label) {
         String text = "Y " + v;
         int w = Ui.width(text, Ui.Font.BOLD);
         Ui.text(ctx, text, Ui.Font.BOLD, Math.clamp(x - w / 2, this.cx, this.cx + this.cw - w), y - 12, color);
      }
   }

   private void pickLevel(double x) {
      int v = Math.clamp(LOW + (int)Math.floor((x - this.cx) * (HIGH - LOW + 1) / this.cw), LOW, HIGH);
      this.change(() -> {
         this.cfg.yMode = AutoMinerConfig.YMode.CUSTOM;
         this.cfg.customTargetY = v;
      });
   }

   private void homes(DrawContext ctx) {
      this.caption(ctx, "Kopalnia");
      this.stepper(ctx, "Numer domu kopalni", "Zapisywany tuż przed wyjściem do skrzynki", this.cfg.mineHome, "", 1, 27, v -> {
         if (v != this.cfg.baseHome) {
            this.cfg.mineHome = v;
         } else {
            this.toast("§cTen numer ma już dom przy skrzynce");
         }
      });
      this.toggle(ctx, "Wróć tam po śmierci", "Do ostatnio zapisanego miejsca", this.cfg.returnAfterDeath, v -> this.cfg.returnAfterDeath = v);
      this.cy += 4;
      this.caption(ctx, "Skrzynka na rudy");
      this.toggleStep(ctx, "Zanoś rudy do skrzynki", "Gdy ekwipunek jest pełny i ma tyle stosów rud", this.cfg.autoStashGold, v -> this.cfg.autoStashGold = v, this.cfg.stashGoldThresholdStacks, " st.", 1, 27, v -> this.cfg.stashGoldThresholdStacks = v);
      if (this.cfg.autoStashGold) {
         boolean home = this.cfg.baseHome > 0;
         this.segments(ctx, "way", new String[]{"Dom z menu /home", "Komenda"}, home ? 0 : 1, i -> this.change(() -> this.cfg.baseHome = i == 0 ? (this.cfg.mineHome == 3 ? 2 : 3) : 0));
         if (home) {
            this.stepper(ctx, "Numer domu przy skrzynce", "Zapisz go sam, stojąc przy skrzynce", this.cfg.baseHome, "", 1, 27, v -> {
               if (v != this.cfg.mineHome) {
                  this.cfg.baseHome = v;
               } else {
                  this.toast("§cTen numer ma już kopalnia");
               }
            });
         } else {
            this.input(ctx, "command", this.cx, this.cy, this.cw);
            this.cy += 22;
         }

         this.chest(ctx);
         this.toggle(ctx, "Do skrzynki zjeżdża się szybem", "Bez współrzędnych mod szuka szybu sam", this.cfg.hasShaft, v -> this.cfg.hasShaft = v);
         if (this.cfg.hasShaft) {
            int w = (this.cw - 80 - GAP * 2) / 2;
            this.input(ctx, "shaftX", this.cx, this.cy, w);
            this.input(ctx, "shaftZ", this.cx + w + GAP, this.cy, w);
            this.button(ctx, this.cx + this.cw - 80, this.cy, 80, 18, "Moja pozycja", Look.PLAIN, () -> {
               if (this.client.player != null) {
                  this.fields.get("shaftX").setText(String.valueOf(this.client.player.getBlockPos().getX()));
                  this.fields.get("shaftZ").setText(String.valueOf(this.client.player.getBlockPos().getZ()));
               }
            });
            this.cy += 24;
         }
      }

      this.cy += 4;
      this.caption(ctx, "Wypróbuj teraz");
      int x = this.cx;
      x += this.button(ctx, x, this.cy, 0, 18, "Odłóż i wróć", Look.SOFT, () -> this.leave(() -> AutoMinerEngine.triggerTestStash(this.client))) + GAP;
      x += this.button(ctx, x, this.cy, 0, 18, "Zapisz kopalnię", Look.PLAIN, () -> this.leave(() -> AutoMinerEngine.triggerTestSaveHome(this.client))) + GAP;
      this.button(ctx, x, this.cy, 0, 18, "Wróć do kopalni", Look.PLAIN, () -> this.leave(() -> AutoMinerEngine.triggerTestReturnHome(this.client)));
      this.cy += 24;
   }

   private void leave(Runnable then) {
      this.close();
      then.run();
   }

   private void chest(DrawContext ctx) {
      boolean set = this.cfg.hasCustomStashChest;
      int h = 46;
      Ui.round(ctx, this.cx, this.cy, this.cw, h, Ui.CARD, set ? Ui.GREEN : Ui.LINE);
      ctx.drawItem(net.minecraft.item.Items.CHEST.getDefaultStack(), this.cx + 8, this.cy + 4);
      String where = set ? "Skrzynka: " + this.cfg.stashChestX + " " + this.cfg.stashChestY + " " + this.cfg.stashChestZ : "Skrzynka nie jest zaznaczona";
      Ui.text(ctx, where, Ui.Font.BOLD, this.cx + 30, this.cy + 4, Ui.TEXT);
      Ui.text(ctx, set ? "Do niej trafiają rudy" : "Mod sam szuka jej przy domu", Ui.Font.SMALL, this.cx + 30, this.cy + 14, set ? Ui.DIM : Ui.AMBER);
      int w = this.button(ctx, this.cx + 7, this.cy + 26, 0, 16, "Zaznacz skrzynkę, na którą patrzę", Look.SOFT, () -> this.toast(AutoMinerClient.markChest(this.client)));
      if (set) {
         this.button(ctx, this.cx + 7 + w + GAP, this.cy + 26, 0, 16, "Zapomnij", Look.PLAIN, () -> this.change(this.cfg::clearCustomStashChest));
      }

      this.cy += h + GAP;
   }

   private void auto(DrawContext ctx) {
      this.toggleStep(ctx, "Jedz automatycznie", "Gdy głód spadnie do tylu, jedzenie w pasku", this.cfg.autoEat, v -> this.cfg.autoEat = v, this.cfg.eatHungerThreshold, "/20", 2, 19, v -> this.cfg.eatHungerThreshold = v);
      this.toggleStep(ctx, "Naprawiaj kilof (/repair)", "Gdy zostanie tyle wytrzymałości", this.cfg.autoRepair, v -> this.cfg.autoRepair = v, this.cfg.repairDurabilityThreshold, "", 5, 300, v -> this.cfg.repairDurabilityThreshold = v);
      this.toggle(ctx, "Sprzedawaj śmieci", "Najpierw /sell, potem /kosz", this.cfg.autoSellJunk, v -> this.cfg.autoSellJunk = v);
      this.toggle(ctx, "Zbieraj to, co wypadnie", "Podchodzi po urobek", this.cfg.collectOreDrops, v -> this.cfg.collectOreDrops = v);
      this.toggle(ctx, "Biegnij, gdy droga jest wolna", null, this.cfg.autoSprint, v -> this.cfg.autoSprint = v);
      this.toggle(ctx, "Kop także w menu Esc", "Gra może działać w tle", this.cfg.mineInEsc, v -> this.cfg.mineInEsc = v);
      this.toggle(ctx, "Mały panel w grze", "Stan, wysokość i tempo w rogu ekranu", this.cfg.showHud, v -> this.cfg.showHud = v);
   }

   private void safety(DrawContext ctx) {
      this.toggle(ctx, "Omijaj zagrożenia", "Lawa, woda, przepaście i sypki piasek", this.cfg.avoidAllHazards, v -> this.cfg.avoidAllHazards = v);
      this.toggle(ctx, "Broń się przed mobami", "Zabija groźne moby, a przed wybuchem ucieka", this.cfg.mobGuard, v -> this.cfg.mobGuard = v);
      this.toggleStep(ctx, "Wyjdź, gdy zbliży się gracz", "Z tylu bloków", this.cfg.disconnectOnPlayer, v -> this.cfg.disconnectOnPlayer = v, this.cfg.playerDisconnectRadius, " m", 10, 128, v -> this.cfg.playerDisconnectRadius = v);
      if (this.cfg.disconnectOnPlayer) {
         this.toggle(ctx, "Pomijaj postacie spoza listy Tab", "Np. boty ze spawna", this.cfg.ignoreNonTabPlayers, v -> this.cfg.ignoreNonTabPlayers = v);
      }

      // Pół serca to jeden krok.
      this.toggleStep(ctx, "Wyjdź, gdy masz mało życia", "Od tylu serc", this.cfg.disconnectOnLowHealth, v -> this.cfg.disconnectOnLowHealth = v, Math.round(this.cfg.minHealthHearts * 2.0F), "½", 2, 20, v -> this.cfg.minHealthHearts = v / 2.0F);
      this.toggle(ctx, "Wyjdź, gdy brak miejsca", "Dopiero gdy nie da się nic sprzedać ani odłożyć", this.cfg.disconnectOnFullInv, v -> this.cfg.disconnectOnFullInv = v);
      this.toggle(ctx, "Pilnuj tylko podczas kopania", null, this.cfg.safetyOnlyWhileMining, v -> this.cfg.safetyOnlyWhileMining = v);
   }

   private void stats(DrawContext ctx) {
      long ms = AutoMinerEngine.getSessionDurationMs();
      int items = AutoMinerEngine.getTotalOreItemsCollected(this.cfg);
      String[][] tiles = {{"Na godzinę", AutoMinerEngine.formatPerHour(items, ms).replace("/h", "").replace("—", "–")}, {"Zebrane sztuki", String.valueOf(items)}, {"Czas kopania", AutoMinerEngine.formatDuration(ms)}};
      int w = (this.cw - GAP * 2) / 3;
      for (int i = 0; i < tiles.length; i++) {
         int x = this.cx + i * (w + GAP);
         Ui.round(ctx, x, this.cy, w, 38, Ui.CARD, Ui.LINE);
         Ui.text(ctx, tiles[i][0], Ui.Font.SMALL, x + 8, this.cy + 5, Ui.DIM);
         Ui.text(ctx, Ui.fit(tiles[i][1], Ui.Font.BIG, w - 12), Ui.Font.BIG, x + 8, this.cy + 20, i == 0 ? Ui.GREEN : Ui.TEXT);
      }

      this.cy += 38 + GAP;
      this.chart(ctx);
      List<OreType> list = new ArrayList<>();
      for (OreType o : OreType.values()) {
         if (AutoMinerEngine.getOreItemsCollected(o) > 0 || AutoMinerEngine.getOreBlocksMined(o) > 0) {
            list.add(o);
         }
      }

      list.sort(Comparator.comparingInt((OreType o) -> -AutoMinerEngine.getOreItemsCollected(o)));
      int most = list.isEmpty() ? 1 : Math.max(1, AutoMinerEngine.getOreItemsCollected(list.getFirst()));
      for (OreType o : list) {
         int count = AutoMinerEngine.getOreItemsCollected(o);
         Ui.round(ctx, this.cx, this.cy, this.cw, 24, Ui.CARD, Ui.LINE);
         ctx.drawItem(o.iconStack(), this.cx + 6, this.cy + 4);
         Ui.text(ctx, o.displayName(), Ui.Font.BOLD, this.cx + 28, this.cy + 4, Ui.TEXT);
         Ui.right(ctx, count + " szt.   " + AutoMinerEngine.formatPerHour(count, ms), Ui.Font.TEXT, this.cx + this.cw - 8, this.cy + 4, Ui.TEXT);
         int bar = this.cw - 36;
         Ui.sprite(ctx, "pill", this.cx + 28, this.cy + 16, bar, 3, Ui.LINE);
         if (count > 0) {
            Ui.sprite(ctx, "pill", this.cx + 28, this.cy + 16, Math.max(4, bar * count / most), 3, 0xFF000000 | o.accentColor());
         }

         this.cy += 24 + GAP;
      }

      this.button(ctx, this.cx, this.cy, 0, 18, "Wyzeruj statystyki", Look.PLAIN, () -> {
         AutoMinerEngine.resetSessionStats(this.client);
         Stats.reset();
      });
      this.cy += 24;
   }

   /** Ile rud wpadło w każdej minucie kopania. */
   private void chart(DrawContext ctx) {
      int h = 74;
      Ui.round(ctx, this.cx, this.cy, this.cw, h, Ui.CARD, Ui.LINE);
      Ui.text(ctx, "Rudy na minutę", Ui.Font.SMALL, this.cx + 8, this.cy + 5, Ui.DIM);
      int[] values = Stats.values();
      int most = 0;
      for (int v : values) {
         most = Math.max(most, v);
      }

      if (most == 0) {
         Ui.center(ctx, "Wykres zacznie się rysować, gdy zaczniesz kopać", Ui.Font.TEXT, this.cx + this.cw / 2, this.cy + h / 2, Ui.DIM);
         this.cy += h + GAP;
         return;
      }

      int x0 = this.cx + 24;
      int y0 = this.cy + h - 12;
      int plotW = this.cw - 32;
      int plotH = h - 30;
      int step = Math.max(1, (most + 2) / 3);
      int limit = step * 3;
      for (int v = 0; v <= limit; v += step) {
         int y = y0 - plotH * v / limit;
         ctx.fill(x0, y, x0 + plotW, y + 1, v == 0 ? 0xFF555C6A : 0x60555C6A);
         Ui.right(ctx, String.valueOf(v), Ui.Font.SMALL, x0 - 4, y - 4, Ui.DIM);
      }

      double slot = (double)plotW / Math.max(12, values.length);
      int hover = -1;
      for (int i = 0; i < values.length; i++) {
         int x = x0 + (int)(i * slot);
         int x2 = Math.max(x + 1, x0 + (int)((i + 1) * slot) - 1);
         boolean over = this.over(x, y0 - plotH, x2 - x + 1, plotH);
         int height = plotH * values[i] / limit;
         if (height > 0) {
            ctx.fillGradient(x, y0 - height, x2, y0, over ? 0xFF8FE9A8 : Ui.GREEN, 0xFF2B5039);
         }

         hover = over ? i : hover;
      }

      if (hover >= 0) {
         int ago = values.length - 1 - hover;
         ctx.drawTooltip(Ui.styled((ago == 0 ? "Teraz" : ago + " min temu") + ": " + values[hover] + " szt.", Ui.Font.SMALL), this.mouseX, this.mouseY);
      }

      this.cy += h + GAP;
   }

   // ---- elementy ----

   private enum Look {
      MAIN(Ui.GREEN, Ui.GREEN, Ui.INK), SOFT(Ui.GREEN_DARK, 0xFF2B5039, Ui.GREEN), PLAIN(Ui.HOVER, 0xFF383E4A, Ui.TEXT), DANGER(Ui.RED_DARK, 0xFF552E32, Ui.RED);

      final int fill;
      final int line;
      final int text;

      Look(int fill, int line, int text) {
         this.fill = fill;
         this.line = line;
         this.text = text;
      }
   }

   /** Szerokość 0 oznacza: tyle, ile zajmie napis. Zwraca szerokość przycisku. */
   private int button(DrawContext ctx, int x, int y, int w, int h, String text, Look look, Runnable action) {
      int width = w > 0 ? w : Ui.width(text, Ui.Font.BOLD) + 16;
      float f = this.fade("b" + text + y / 40, this.over(x, y, width, h) ? 1.0F : 0.0F);
      Ui.round(ctx, x, y, width, h, Ui.mix(look.fill, 0xFFFFFFFF, f * 0.1F), look.line);
      Ui.center(ctx, text, Ui.Font.BOLD, x + width / 2, y + (h - 8) / 2, look.text);
      this.hit(x, y, width, h, action);
      return width;
   }

   private void caption(DrawContext ctx, String text) {
      Ui.text(ctx, text, Ui.Font.SMALL, this.cx + 1, this.cy, Ui.DIM);
      this.cy += 12;
   }

   private void hint(DrawContext ctx, String text) {
      Ui.text(ctx, Ui.fit(text, Ui.Font.SMALL, this.cw), Ui.Font.SMALL, this.cx + 1, this.cy, Ui.DIM);
      this.cy += 14;
   }

   private int row(DrawContext ctx, String label, String hint, int room) {
      int h = 26;
      boolean over = this.over(this.cx, this.cy, this.cw, h);
      Ui.round(ctx, this.cx, this.cy, this.cw, h, over ? 0xFF1F232A : Ui.CARD, Ui.LINE);
      int width = this.cw - room - 14;
      if (hint == null) {
         Ui.text(ctx, Ui.fit(label, Ui.Font.BOLD, width), Ui.Font.BOLD, this.cx + 9, this.cy + 9, Ui.TEXT);
      } else {
         Ui.text(ctx, Ui.fit(label, Ui.Font.BOLD, width), Ui.Font.BOLD, this.cx + 9, this.cy + 4, Ui.TEXT);
         Ui.text(ctx, Ui.fit(hint, Ui.Font.SMALL, width), Ui.Font.SMALL, this.cx + 9, this.cy + 14, Ui.DIM);
      }

      int y = this.cy;
      this.cy += h + GAP;
      return y;
   }

   private void toggle(DrawContext ctx, String label, String hint, boolean on, Consumer<Boolean> set) {
      int y = this.row(ctx, label, hint, 34);
      this.knob(ctx, label, y, on);
      this.hit(this.cx, y, this.cw, 26, () -> this.change(() -> set.accept(!on)));
   }

   private void knob(DrawContext ctx, String label, int y, boolean on) {
      float f = this.fade("t" + label, on ? 1.0F : 0.0F);
      int x = this.cx + this.cw - 31;
      Ui.sprite(ctx, "pill", x, y + 7, 22, 12, Ui.mix(0xFF3B414E, Ui.GREEN, f));
      Ui.sprite(ctx, "dot", x + 2 + Math.round(10.0F * f), y + 9, 8, 8, 0xFFFFFFFF);
   }

   private void stepper(DrawContext ctx, String label, String hint, int value, String unit, int min, int max, IntConsumer set) {
      int y = this.row(ctx, label, hint, 84);
      this.steps(ctx, this.cx + this.cw - 81, y, value, unit, min, max, set);
   }

   private void toggleStep(DrawContext ctx, String label, String hint, boolean on, Consumer<Boolean> setOn, int value, String unit, int min, int max, IntConsumer set) {
      int y = this.row(ctx, label, hint, on ? 114 : 34);
      this.knob(ctx, label, y, on);
      this.hit(this.cx, y, this.cw, 26, () -> this.change(() -> setOn.accept(!on)));
      if (on) {
         this.steps(ctx, this.cx + this.cw - 110, y, value, unit, min, max, set);
      }
   }

   /** Minus, wartość, plus. Działa też kółko myszy, a z Shiftem krok jest dziesięć razy większy. */
   private void steps(DrawContext ctx, int x, int y, int value, String unit, int min, int max, IntConsumer set) {
      IntConsumer by = d -> {
         int step = MinecraftClient.getInstance().isShiftPressed() ? 10 : 1;
         this.change(() -> set.accept(Math.clamp(value + d * step, min, max)));
      };
      Ui.round(ctx, x, y + 5, 72, 16, Ui.FIELD, Ui.LINE);
      // Serca liczą się co pół.
      String text = unit.equals("½") ? (value % 2 == 0 ? String.valueOf(value / 2) : value / 2 + ",5") + " ♥" : value + unit;
      Ui.center(ctx, text, Ui.Font.BOLD, x + 36, y + 9, Ui.TEXT);
      this.hits.add(new Hit(x, y + 5, 72, 16, null, by, true));
      for (int d = -1; d <= 1; d += 2) {
         int bx = d < 0 ? x + 1 : x + 55;
         boolean over = this.over(bx, y + 6, 16, 14);
         if (over) {
            Ui.soft(ctx, bx, y + 6, 16, 14, Ui.HOVER);
         }

         Ui.center(ctx, d < 0 ? "−" : "+", Ui.Font.BOLD, bx + 8, y + 9, over ? Ui.GREEN : Ui.DIM);
         int dir = d;
         this.hits.add(new Hit(bx, y + 6, 16, 14, b -> by.accept(dir), by, true));
      }
   }

   private void segments(DrawContext ctx, String id, String[] names, int now, IntConsumer pick) {
      int h = 20;
      Ui.round(ctx, this.cx, this.cy, this.cw, h, Ui.FIELD, Ui.LINE);
      int w = (this.cw - 4) / names.length;
      float at = this.slide(id, now);
      Ui.round(ctx, this.cx + 2 + Math.round(at * w), this.cy + 2, w, h - 4, 0xFF2D323D);
      for (int i = 0; i < names.length; i++) {
         int x = this.cx + 2 + i * w;
         boolean on = i == now;
         Ui.center(ctx, names[i], on ? Ui.Font.BOLD : Ui.Font.TEXT, x + w / 2, this.cy + 6, on || this.over(x, this.cy, w, h) ? Ui.TEXT : Ui.DIM);
         int index = i;
         this.hit(x, this.cy, w, h, () -> pick.accept(index));
      }

      this.cy += h + GAP;
   }

   private void input(DrawContext ctx, String id, int x, int y, int w) {
      TextFieldWidget f = this.fields.get(id);
      Ui.round(ctx, x, y, w, 18, Ui.FIELD, f.isFocused() ? Ui.GREEN : Ui.LINE);
      f.setX(x + 7);
      f.setY(y + 5);
      f.setWidth(w - 14);
      f.setVisible(this.visible(y, 18));
      f.render(ctx, this.mouseX, this.mouseY, 0.0F);
   }

   // ---- mysz i klawiatura ----

   private boolean visible(int y, int h) {
      return y + h > this.viewTop && y < this.viewBottom;
   }

   private boolean over(int x, int y, int w, int h) {
      return this.mouseX >= x && this.mouseY >= y && this.mouseX < x + w && this.mouseY < y + h && (!this.inside || this.inContent(this.mouseX, this.mouseY));
   }

   private void hit(int x, int y, int w, int h, Runnable action) {
      this.hits.add(new Hit(x, y, w, h, b -> action.run(), null, this.inside));
   }

   private boolean inContent(double mx, double my) {
      return mx >= this.cx - 2 && my >= this.viewTop && my < this.viewBottom;
   }

   /** To, co narysowane później, leży na wierzchu. Schowane pod nagłówkiem się nie klika. */
   private Hit under(double mx, double my) {
      for (int i = this.hits.size() - 1; i >= 0; i--) {
         Hit h = this.hits.get(i);
         if (h.press != null && h.has(mx, my) && (!h.content || this.inContent(mx, my))) {
            return h;
         }
      }

      return null;
   }

   @Override
   public boolean mouseClicked(Click click, boolean doubled) {
      if (super.mouseClicked(click, doubled)) {
         return true;
      }

      this.setFocused(null);
      Hit h = this.under(click.x(), click.y());
      if (h == null || click.button() != GLFW.GLFW_MOUSE_BUTTON_LEFT) {
         return false;
      }

      this.mouseX = (int)click.x();
      this.mouseY = (int)click.y();
      this.client.getSoundManager().play(PositionedSoundInstance.ui(SoundEvents.UI_BUTTON_CLICK.value(), 1.0F, 0.2F));
      h.press.accept(0);
      return true;
   }

   @Override
   public boolean mouseDragged(Click click, double dx, double dy) {
      if (this.dragLevel) {
         this.pickLevel(click.x());
         return true;
      }

      return super.mouseDragged(click, dx, dy);
   }

   @Override
   public boolean mouseReleased(Click click) {
      this.dragLevel = false;
      return super.mouseReleased(click);
   }

   @Override
   public boolean mouseScrolled(double mx, double my, double sideways, double amount) {
      for (int i = this.hits.size() - 1; i >= 0; i--) {
         Hit h = this.hits.get(i);
         if (h.wheel != null && h.has(mx, my) && this.inContent(mx, my)) {
            h.wheel.accept(amount > 0.0 ? 1 : -1);
            return true;
         }
      }

      this.scrollTo = Math.clamp(this.scrollTo - (float)amount * 26.0F, 0.0F, (float)this.maxScroll);
      return true;
   }

   @Override
   public boolean keyPressed(KeyInput input) {
      boolean typing = this.getFocused() instanceof TextFieldWidget;
      if (typing && (input.key() == GLFW.GLFW_KEY_ENTER || input.key() == GLFW.GLFW_KEY_KP_ENTER)) {
         if (this.getFocused() == this.fields.get("block")) {
            this.addBlock();
         } else {
            this.setFocused(null);
         }

         return true;
      }

      if (!typing && AutoMinerClient.isGuiKey(input)) {
         this.close();
         return true;
      }

      return super.keyPressed(input);
   }

   // ---- animacje ----

   private float fade(String id, float target) {
      return this.fades.merge(id, target, (now, t) -> Math.abs(t - now) < 0.01F ? t : now + (t - now) * (1.0F - (float)Math.exp(-this.frame * 16.0F)));
   }

   private float slide(String id, int target) {
      return this.fade("s" + id, target);
   }

   private boolean nether() {
      return this.client != null && this.client.world != null && this.client.world.getRegistryKey() == World.NETHER;
   }
}
