// Imita, com os mesmos nomes, a luta do jogo e os dois botões dela. O servidor inverte o automático a cada
// pedido e responde no quadro seguinte. Para refazer o automatico.abc: veja src/esquecidos.rs.
package base {
    public class ApplicationData {
        public static var singleton:ApplicationData = new ApplicationData();
        public static var luta:Object = {isFighting: false, isWin: false, startTime: -1, isWatch: false};
        public function getModel(nome:String):Object { return nome == "battleStart" ? luta : null; }
    }
}

package com.tencent.morefun.naruto.plugin.battle.data {
    public class BattleData {
        public static var singleton:BattleData = new BattleData();
        public var fightType:int = 5;
        public var isReplay:Boolean;
        public var isSharedReplaying:Boolean;
        public var isAutoChallenge:Boolean;
    }
}

package com.tencent.morefun.naruto.plugin.battle.data {
    public class BattleTypeGroup {
        public static var automatico:Object = {};
        public static var veloz:Object = {};
        public static function isEnableAutoType(tipo:int):Boolean { return tipo != 15; }
        public static function getAutoStatus(tipo:int):Boolean { return automatico[tipo]; }
        public static function isEnableSpeedType(tipo:int):Boolean { return tipo != 15; }
        public static function getSpeedStatus(tipo:int):Boolean { return veloz[tipo]; }
    }
}

package com.tencent.morefun.naruto.plugin.battle.view {
    import flash.display.MovieClip;
    import flash.display.Sprite;
    import flash.events.Event;
    import flash.events.KeyboardEvent;

    public class BattleView extends Sprite {
        private var _uiShowing:Boolean = true;
        private var viewUI:Object = {skillPanelView: {visible: true}};
        private var autoFightBtn:Object = {visible: true, disable: false, selected: false};
        private var speedUpBtn:Object = {visible: true};
        private var fightOverView:Sprite;
        private var skillBtns:Array = [new SkillButtonView(1, 20, 0), new SkillButtonView(2, 20, 0), new SkillButtonView(3, 20, 2)];
        private var uiData:Object = {self: {mp: 60, mpMax: 100}, ours: [], theirs: []};
        public static var usadas:Array = [];
        public static var mudo:Boolean;
        public function BattleView() {
            for (var i:int = 1; i < 5; i++) {
                uiData.ours[0] = {ninjas: (uiData.ours[0] ? uiData.ours[0].ninjas : []).concat({pos: i, hp: 50, hpMax: 50})};
                uiData.theirs[0] = {ninjas: (uiData.theirs[0] ? uiData.theirs[0].ninjas : []).concat({pos: 100 + i, id: 11000000 + i, hp: 50, hpMax: 50})};
            }
            addEventListener(Event.ADDED_TO_STAGE, entrar);
            addEventListener(Event.REMOVED_FROM_STAGE, sair);
        }
        private function entrar(_:Event):void { stage.addEventListener(KeyboardEvent.KEY_UP, onKeyDown); }
        private function sair(_:Event):void { stage.removeEventListener(KeyboardEvent.KEY_UP, onKeyDown); }
        private function onKeyDown(tecla:KeyboardEvent):void {
            var botao:SkillButtonView = skillBtns[[81, 87, 69, 82].indexOf(tecla.keyCode)];
            if (!botao || botao.disabled) return;
            usadas.push(botao.skillId);
            if (mudo) return;
            uiData.self.mp -= 20;
            botao.gastar();
        }
        public function rodada():void { for each (var botao:SkillButtonView in skillBtns) botao.voltar(); }
        public function marcar(sim:Boolean):void { autoFightBtn.selected = sim; }
        public function travar():void { autoFightBtn.disable = true; }
        public function acabar():void { fightOverView = new Sprite(); }
    }
}

package com.tencent.morefun.naruto.plugin.battle.view {
    import flash.display.Sprite;

    public class SkillButtonView extends Sprite {
        private var _cd:int;
        private var _mp:int;
        private var _lock:Boolean;
        private var _lackSp:Boolean;
        private var _lackMp:Boolean;
        private var _died:Boolean;
        private var _controlled:Boolean;
        public var skillId:int;
        public var ninjaPos:int = 1;
        public function SkillButtonView(skillId:int, mp:int, cd:int) { this.skillId = skillId; _mp = mp; _cd = cd; }
        public function get disabled():Boolean { return _cd > 0; }
        public function gastar():void { _cd = 2; }
        public function voltar():void { _cd = 0; }
    }
}

package com.tencent.morefun.naruto.plugin.motion.manager {
    import com.tencent.morefun.naruto.plugin.motion.manager.ninja.NinjaManager;

    public class FightManagerCenter {
        private static var _ninjaMgr:NinjaManager;
        public static function get ninjaMgr():NinjaManager { return _ninjaMgr ||= new NinjaManager(); }
    }
}

package com.tencent.morefun.naruto.plugin.motion.manager.ninja {
    import com.tencent.morefun.naruto.plugin.motion.manager.FightManagerCenter;

    public class Ninja {
        private var pos:int;
        public function Ninja(pos:int) { this.pos = pos; }
        public function get isSelected():Boolean { return FightManagerCenter.ninjaMgr.escolhido(pos); }
        public function setMouseSelected(sim:Boolean):void { FightManagerCenter.ninjaMgr.escolher(pos); }
    }
}

package com.tencent.morefun.naruto.plugin.motion.manager.ninja {
    public class NinjaManager {
        public var escolhas:Array = [];
        private var atual:int;
        private var ninjas:Object = {};
        public function limpar():void { atual = 0; }
        public function getNinjaByPos(pos:int):Object {
            if (!ninjas[pos]) ninjas[pos] = new Ninja(pos);
            return ninjas[pos];
        }
        public function escolher(pos:int):void { atual = pos; escolhas.push(pos); }
        public function escolhido(pos:int):Boolean { return atual == pos; }
        public function getNinjaInfoByPos(pos:int):Object { return {speed: pos < 100 ? 900 : 500}; }
    }
}

package com.tencent.morefun.naruto.plugin.battle.notice {
    public class Servidor {
        public static var pedidos:Array = [];
        public static var feitos:Array = [];
    }
}

package com.tencent.morefun.naruto.plugin.battle.notice {
    public class RequestAutoFightNotice {
        private var sim:Boolean;
        public function RequestAutoFightNotice(sim:Boolean) { this.sim = sim; }
        public function send():void { Servidor.pedidos.push("automatico"); Servidor.feitos.push("automatico:" + sim); }
    }
}

package com.tencent.morefun.naruto.plugin.battle.notice {
    public class RequestSpeedUpNotice {
        private var sim:Boolean;
        public function RequestSpeedUpNotice(sim:Boolean) { this.sim = sim; }
        public function send():void { Servidor.pedidos.push(sim ? "veloz" : "normal"); Servidor.feitos.push("veloz:" + sim); }
    }
}

package {
    import flash.display.MovieClip;
    import flash.events.Event;
    import base.ApplicationData;
    import com.tencent.morefun.naruto.plugin.battle.data.BattleData;
    import com.tencent.morefun.naruto.plugin.battle.data.BattleTypeGroup;
    import com.tencent.morefun.naruto.plugin.battle.notice.RequestAutoFightNotice;
    import com.tencent.morefun.naruto.plugin.battle.notice.RequestSpeedUpNotice;
    import com.tencent.morefun.naruto.plugin.battle.notice.Servidor;
    import com.tencent.morefun.naruto.plugin.battle.view.BattleView;
    import com.tencent.morefun.naruto.plugin.motion.manager.FightManagerCenter;

    public class Principal extends MovieClip {
        private static var classes:Array = [FightManagerCenter, RequestAutoFightNotice, RequestSpeedUpNotice];
        private static var eu:Principal;
        private static var tela:BattleView;
        private static var lutas:int;

        public function Principal() {
            eu = this;
            addEventListener(Event.ENTER_FRAME, atender);
        }

        private static function atender(_:Event):void {
            var tipo:int = BattleData.singleton.fightType;
            for each (var pedido:String in Servidor.pedidos) {
                if (pedido != "automatico") { BattleTypeGroup.veloz[tipo] = pedido == "veloz"; continue; }
                BattleTypeGroup.automatico[tipo] = !BattleTypeGroup.automatico[tipo];
                if (tela) tela.marcar(BattleTypeGroup.automatico[tipo]);
            }
            Servidor.pedidos = [];
        }

        public static function registro(_:int):String { return Servidor.feitos.join(" "); }

        // Ao abrir, o jogo repete sozinho o automático que estava ligado.
        public static function lutar(tipo:int):String {
            fechar(0);
            BattleData.singleton.fightType = tipo;
            ApplicationData.luta.isFighting = true;
            ApplicationData.luta.startTime = ++lutas;
            tela = new BattleView();
            FightManagerCenter.ninjaMgr.limpar();
            if (BattleTypeGroup.automatico[tipo]) tela.marcar(true);
            eu.addChild(tela);
            return "";
        }

        public static function vencer(_:int):String {
            ApplicationData.luta.isWin = true;
            ApplicationData.luta.isFighting = false;
            tela.acabar();
            return "";
        }

        public static function fechar(_:int):String {
            if (tela) eu.removeChild(tela);
            tela = null;
            ApplicationData.luta.isFighting = false;
            ApplicationData.luta.startTime = -1;
            return "";
        }

        public static function usadas(_:int):String { return BattleView.usadas.join(" "); }
        public static function rodada(_:int):String { tela.rodada(); return ""; }
        public static function marcados(_:int):String { return FightManagerCenter.ninjaMgr.escolhas.join(" "); }
        public static function marcar(pos:int):String { FightManagerCenter.ninjaMgr.escolher(pos); return ""; }
        public static function calar(_:int):String { BattleView.mudo = true; return ""; }

        public static function assistir(_:int):String { ApplicationData.luta.isWatch = true; return ""; }
    }
}
