package com.xiantek.proxymod.mixin;

import com.xiantek.proxymod.LightMode;
import com.xiantek.proxymod.ProxyScreen;
import com.xiantek.proxymod.Texts;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.client.gui.components.events.GuiEventListener;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.multiplayer.JoinMultiplayerScreen;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

import java.util.List;

@Mixin(JoinMultiplayerScreen.class)
abstract class JoinMultiplayerScreenMixin extends Screen {
    @Unique
    private Button proxymod$button;
    @Unique
    private Button proxymod$lightButton;

    private JoinMultiplayerScreenMixin(Component title) {
        super(title);
    }

    @Inject(method = "init", at = @At("TAIL"))
    private void proxymod$addButton(CallbackInfo ci) {
        // init() runs only once for this screen, so the label is also refreshed on return from the settings.
        if (proxymod$button == null) {
            proxymod$button = addRenderableWidget(Button.builder(Texts.menuButton(),
                    button -> minecraft.setScreen(new ProxyScreen(this))).bounds(5, 5, 80, 20).build());
            proxymod$lightButton = addRenderableWidget(Button.builder(Texts.lightButton(), button -> {
                LightMode.toggle(minecraft);
                button.setMessage(Texts.lightButton());
            }).bounds(width - 105, 5, 100, 20).tooltip(Tooltip.create(Texts.lightHint())).build());
            proxymod$putFirst(proxymod$button);
            proxymod$putFirst(proxymod$lightButton);
        }
    }

    /** The game gives a click to the first widget under the mouse, which can be an invisible one of another mod. */
    @Unique
    @SuppressWarnings("unchecked")
    private void proxymod$putFirst(GuiEventListener widget) {
        List<GuiEventListener> widgets = (List<GuiEventListener>) children();
        widgets.remove(widget);
        widgets.addFirst(widget);
    }

    @Inject(method = "repositionElements", at = @At("TAIL"))
    private void proxymod$refreshButton(CallbackInfo ci) {
        if (proxymod$button != null) {
            proxymod$button.setMessage(Texts.menuButton());
            proxymod$lightButton.setX(width - 105);
        }
    }
}
