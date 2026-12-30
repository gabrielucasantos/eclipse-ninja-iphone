// Imita, com os mesmos nomes, a luta do jogo e as esotéricas dela.
// Para refazer o combate.abc: veja src/esquecidos.rs.
package base {
    public class ApplicationData {
        public static var singleton:ApplicationData = new ApplicationData();
        public static var luta:Object = {isWatch: false};
        public function getModel(nome:String):Object { return nome == "battleStart" ? luta : null; }
    }
}

package com.tencent.morefun.naruto.plugin.battle.data {
    public class BattleData {
        public static var singleton:BattleData = new BattleData();
        public var fightType:int = 5;
        public var curRound:int = 1;
        public var isReplay:Boolean;
        public var isSharedReplaying:Boolean;
    }
}

package com.tencent.morefun.naruto.plugin.battle.view {
    import flash.display.MovieClip;
    import flash.display.Sprite;
    import flash.events.Event;
    import flash.events.KeyboardEvent;

    public class BattleView extends Sprite {
        private var autoFightBtn:Object = {selected: false};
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
        public function ferir():void { for each (var ninja:Object in uiData.theirs[0].ninjas) ninja.hp = 25; }
        public function ligarOAutomatico():void { autoFightBtn.selected = true; }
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

package {
    import flash.display.MovieClip;
    import base.ApplicationData;
    import com.tencent.morefun.naruto.plugin.battle.data.BattleData;
    import com.tencent.morefun.naruto.plugin.battle.view.BattleView;
    import com.tencent.morefun.naruto.plugin.motion.manager.FightManagerCenter;

    public class Principal extends MovieClip {
        private static var classes:Array = [FightManagerCenter];
        private static var eu:Principal;
        private static var tela:BattleView;

        public function Principal() { eu = this; }

        public static function lutar(tipo:int):String {
            fechar(0);
            BattleData.singleton.fightType = tipo;
            tela = new BattleView();
            FightManagerCenter.ninjaMgr.limpar();
            eu.addChild(tela);
            return "";
        }

        public static function vencer(_:int):String { tela.acabar(); return ""; }
        public static function automatico(_:int):String { tela.ligarOAutomatico(); return ""; }

        public static function fechar(_:int):String {
            if (tela) eu.removeChild(tela);
            tela = null;
            return "";
        }

        public static function usadas(_:int):String { return BattleView.usadas.join(" "); }
        public static function rodada(_:int):String { tela.rodada(); return ""; }
        // A rodada seguinte, com os inimigos feridos.
        public static function virar(_:int):String { tela.ferir(); BattleData.singleton.curRound++; return ""; }
        public static function marcados(_:int):String { return FightManagerCenter.ninjaMgr.escolhas.join(" "); }
        public static function marcar(pos:int):String { FightManagerCenter.ninjaMgr.escolher(pos); return ""; }
        public static function calar(_:int):String { BattleView.mudo = true; return ""; }

        public static function assistir(_:int):String { ApplicationData.luta.isWatch = true; return ""; }
    }
}
