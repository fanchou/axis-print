# AXIS Forms · 12 件 Blender 雕塑

总览图按下表顺序排列，每行四件。每个 STL 包含一个闭合实体，坐标单位为毫米。表中尺寸为切片路径包围盒的近似值。

|模型|STL|尺寸 mm|三角面|层数|运动段|
|---|---|---|---:|---:|---:|
|日冕星轨仪|halo.stl|77 × 66 × 87|21,316|363|99,206|
|潮汐迷宫|gyre.stl|54 × 54 × 54|78,450|226|318,688|
|熔岩龙首|wyrm.stl|63 × 59 × 83|13,558|347|81,156|
|绯色睡莲|bloom.stl|88 × 86 × 46|23,682|194|210,615|
|霜冠城堡|citadel.stl|72 × 72 × 92|35,886|385|332,080|
|三叶极光结|knot.stl|76 × 79 × 40|22,092|168|132,598|
|鹦鹉螺化石|nautilus.stl|55 × 40 × 71|18,098|297|72,162|
|远征号火箭|rocket.stl|41 × 41 × 80|20,366|334|93,051|
|深海水母|medusa.stl|66 × 66 × 78|29,174|325|191,128|
|旋纹镂空灯罩|lantern.stl|64 × 64 × 80|34,482|335|192,245|
|装甲圣甲虫|scarab.stl|83 × 72 × 40|13,324|166|65,836|
|卷须章鱼|octo.stl|92 × 92 × 43|15,620|181|74,289|

## 使用与复测

在 AXIS PRINT v1.9.0 的「样件库 → Blender」打开任意一件。全部为单色 STL，图中的材质只在 Blender 工程中保留。星轨仪为一体雕塑，各轨环固定。12 件在 Windows 本机的模拟打印均已完成，耗时 89.614 秒，预设层高 0.24 mm、填充 14%、打印速度 160 mm/s。以软件预检零告警为准，没有验证实机悬挑、最小壁厚、桥接和稳定性。用于实物打印前请在目标机型对应切片器中检查支撑和附着。

## 源码复现

在源码根目录用 Blender 5.2.1 LTS 后台运行。建模使用与 Blender 内置 Python 3.13 匹配的 manifold3d 4.0.0，正常使用 .blend、STL 和模拟器均无需安装该库。重建会覆盖生成文件，请保留手工编辑副本。

```powershell
python -m pip install --no-deps --target build/modules manifold3d==4.0.0
blender -b --factory-startup --python-exit-code 1 -P blender/studio.py -- build/modules
blender -b --factory-startup blender/AXIS-Forms.blend --python-exit-code 1 -P blender/preview.py
python -B blender/catalog.py build/AXIS-Print-v1.9.0
```

studio.py 以构造实体几何和参数曲面生成网格，通过 Blender BMesh 检查边、顶点、朝向及体积，并用 BVH 检测不共顶点三角面的相交。潮汐迷宫只保留主实体，过滤边缘采样产生的微小孤岛。preview.py 为渲染临时调整摆放和显示比例，不覆盖 .blend。catalog.py 使用发布版内核切片并生成样件卡片。
