using System;
using System.IO;
using System.Text;
using System.Globalization;
using System.Windows.Forms;
using C = CncCostCalc;

class Tests
{
    static int checks;
    static void Check(bool valid, string name)
    {
        if (!valid) throw new Exception(name);
        checks++;
    }

    static void Invalid(Action action)
    {
        try { action(); }
        catch (FormatException) { checks++; return; }
        throw new Exception("Ожидалась ошибка ввода");
    }

    static C.Order Sample()
    {
        return new C.Order { Qty=10, X=90, Y=90, Z=5, SheetX=1000, SheetY=1000,
            Thickness=5, SheetPrice=2000, Minutes=60, Rate=500, Cutters=1200,
            Changes=2, ChangeCost=100, Preparation=300, Finish=10, Markup=30,
            Minimum=300, Stock=C.Materials[3] };
    }

    static void TestMath()
    {
        C.Order o = Sample();
        var q = o.Calculate();
        Check(q.MaterialCost==200 && q.Machine==550 && q.Wear==110, "Статьи затрат");
        Check(q.Cost==1460 && q.Unit==190 && q.Total==1900 && q.Profit==440, "Партия");
        o.Tax=6;
        q=o.Calculate();
        Check(q.Total==2020 && q.Profit==438.8m, "Налог");
        o.Tax=100;
        Invalid(delegate { o.Calculate(); });
        o=Sample();
        o.UsedX=400; o.UsedY=500;
        Check(o.Calculate().MaterialCost==400, "Кусок на партию");
        o.UsedY=0;
        Invalid(delegate { o.Calculate(); });
        o=Sample(); o.Z=6;
        Invalid(delegate { o.Calculate(); });
        o.Z=5; o.X=1100;
        Invalid(delegate { o.Calculate(); });
        o.X=90; o.Qty=1.5m;
        Invalid(delegate { o.Calculate(); });
        o.Qty=0;
        Invalid(delegate { o.Calculate(); });
        o=Sample(); o.Qty=7; o.Minimum=1780;
        Check(o.Calculate().Total==1785, "Минимум защищён даже при округлении вниз");
        o=Sample(); o.Rate=4000000000m;
        Check(o.Calculate().Total>int.MaxValue, "Большой заказ");
        Check(C.CutterPrice("500,5 + 300.25")==800.75m, "Дробные цены");
        foreach (var bad in new [] {"10+", "100+abc", "-5", "NaN", "1.2.3"})
            Invalid(delegate { C.CutterPrice(bad); });
    }

    static void TestForm(string path)
    {
        File.WriteAllText(path, "mat=99\r\nmrate=600\r\nsz=6\r\nmargin=0\r\nminord=0");
        using (var form = new C.CalculatorForm(new C.Model(), path))
        {
            Func<string,Control> get = key => form.Controls.Find(key, true)[0];
            Check(get("mrate").Text=="600" && get("sz").Text=="6", "Настройки");
            get("qty").Text="10";
            get("time").Text="60";
            Check(get("copy").Enabled && get("result").Text.Contains("1 ч 6 мин"), "Время партии");
            ((CheckBox)get("perPart")).Checked=true;
            Check(get("result").Text.Contains("11 ч 0 мин"), "Время на штуку");
            get("time").Text="0,04";
            get("qty").Text="1500";
            Check(get("result").Text.Contains("1 ч 6 мин"), "Малое время");
            get("qty").Text="1,5";
            Check(!get("copy").Enabled, "Блокировка");
            get("qty").Text="1";
            get("cprice").Text="100+";
            Check(!get("copy").Enabled, "Нет устаревшей цены");
            get("cprice").Text="";
            get("time").Text="";
            Check(!get("copy").Enabled, "Нет времени");
            get("reserve").Text="0";
            get("time").Text="60";
            Check(get("result").Text.Contains("1 ч 0 мин"), "Без запаса");
            form.ResetOrder();
            Check(!get("copy").Enabled && get("time").Text=="" && !((CheckBox)get("perPart")).Checked, "Сброс");
            form.SaveSettings();
            Check(File.ReadAllText(path).Contains("reserve=0"), "Сохранение");
            Check(get("x").Width>20 && get("result").Height>0, "Раскладка полей");
        }
    }

    static void Scenarios(string path)
    {
        var csv = new StringBuilder("Деталь;Материал;X;Y;Z;Мин/шт;Фреза;Лист 1000x1000;Шт;Ставка;Минимум;Материал партии;Себестоимость;Цена шт;Партия;Без материала партия").AppendLine();
        string[] names={"Панно","Табличка","Рельеф","Панель","Кронштейн","Пластина"};
        int[] x={300,200,250,300,100,80}, y={200,100,150,200,60,50}, z={18,5,20,6,10,2};
        decimal[] times={30,1.2m,60,1.5m,15,3};
        int[] tools={900,1000,1200,1200,1600,900}, sheets={1500,4000,5000,900,15000,6000};
        var ru=CultureInfo.GetCultureInfo("ru-RU");
        for (int i=0;i<6;i++)
        foreach (int qty in new[]{1,10,50})
        foreach (int rate in new[]{500,1100})
        {
            var o=new C.Order { Qty=qty, X=x[i], Y=y[i], Z=z[i], Thickness=z[i], SheetX=1000, SheetY=1000,
                Stock=C.Materials[i], Cutters=tools[i], SheetPrice=sheets[i], Minutes=times[i]*qty,
                Rate=rate, Minimum=rate==500 ? 300 : 1000, Markup=30 };
            var q=o.Calculate();
            o.SheetPrice=0;
            var service=o.Calculate();
            Check(q.Total==q.Unit*qty && q.Total>=o.Minimum && q.Total>=service.Total, names[i]);
            csv.AppendLine(string.Format(ru,"{0};{1};{2};{3};{4};{5};{6};{7};{8};{9};{10};{11:F2};{12:F2};{13:F0};{14:F0};{15:F0}",
                names[i], o.Stock.Name,o.X,o.Y,o.Z,times[i],tools[i],sheets[i],qty,rate,o.Minimum,
                q.MaterialCost,q.Cost,q.Unit,q.Total,service.Total));
        }
        Check(csv.ToString().Split(new[]{Environment.NewLine},StringSplitOptions.RemoveEmptyEntries).Length==37,"Строки CSV");
        File.WriteAllText(path,csv.ToString(),Encoding.UTF8);
    }

    [STAThread]
    static void Main(string[] args)
    {
        try {
            TestMath();
            TestForm(args[0]);
            Scenarios(args[1]);
            Console.WriteLine("OK: " + checks);
        } catch (Exception ex) { Console.Error.WriteLine(ex); Environment.ExitCode=1; }
    }
}
